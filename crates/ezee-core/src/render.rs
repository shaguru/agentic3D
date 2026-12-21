//! Small deterministic CPU path tracer for the implemented opaque PBR subset.
use crate::{
    linear_to_srgb, EvaluationTarget, EzeeError, Material, MaterialBlendMode, Result, Scene,
    TextureColorSpace, TextureImage,
};
use glam::{Vec2, Vec3};
use image::ImageEncoder;
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeMap, BTreeSet},
    io::{Seek, SeekFrom, Write},
    path::Path,
    sync::{
        atomic::{AtomicBool, AtomicU32, Ordering},
        Arc,
    },
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct RenderCamera {
    pub position: [f32; 3],
    pub target: [f32; 3],
    pub up: [f32; 3],
    pub fov_degrees: f32,
    /// Circular lens radius in scene units. Zero keeps the legacy pinhole path.
    #[serde(default)]
    #[schemars(range(min = 0.0, max = 1000000.0))]
    pub aperture_radius: f32,
    /// Distance along camera forward to the perpendicular focal plane.
    #[serde(default = "default_focus_distance")]
    #[schemars(range(min = 0.0001, max = 100000000.0))]
    pub focus_distance: f32,
}

fn default_focus_distance() -> f32 {
    10.0
}
impl Default for RenderCamera {
    fn default() -> Self {
        Self {
            position: [5.0, -7.0, 5.0],
            target: [0.0; 3],
            up: [0.0, 0.0, 1.0],
            fov_degrees: 45.0,
            aperture_radius: 0.0,
            focus_distance: default_focus_distance(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct PointLight {
    pub name: String,
    pub position: [f32; 3],
    /// Scene-linear RGB and radiant intensity; inverse-square falloff in meters.
    pub color: [f32; 3],
    pub intensity: f32,
}
impl Default for PointLight {
    fn default() -> Self {
        Self {
            name: "Key".into(),
            position: [4.0, -4.0, 6.0],
            color: [1.0; 3],
            intensity: 250.0,
        }
    }
}

/// Shared by render validation and the native viewport's GPU light upload.
pub const MAX_POINT_LIGHTS: usize = 32;

/// Deterministic world-space lighting around the scene origin. These use the
/// existing point lights and constant environment, without creating scene objects.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub enum LightPreset {
    // Neutral studio key/fill: cool fill and a dark blue-gray environment.
    Studio,
    // Warm key, cool fill and a bright rear rim light.
    ThreePoint,
    // Neutral product key/fill with a light gray environment.
    Product,
    // Broad cool environment with one overhead point source; shadows stay hard.
    Overcast,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize, schemars::JsonSchema)]
#[serde(default, deny_unknown_fields)]
pub struct RenderSettings {
    pub camera: RenderCamera,
    pub lights: Vec<PointLight>,
    pub environment: [f32; 3],
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub max_bounces: u32,
    pub seed: u64,
}
impl Default for RenderSettings {
    fn default() -> Self {
        Self {
            camera: Default::default(),
            lights: vec![PointLight::default()],
            environment: [0.08, 0.10, 0.14],
            width: 640,
            height: 480,
            samples: 8,
            max_bounces: 2,
            seed: 0,
        }
    }
}

impl RenderSettings {
    /// Replace lighting while retaining camera, output, sampling, bounce and
    /// seed values. Validation failure leaves the original settings untouched.
    pub fn apply_light_preset(&mut self, preset: LightPreset) -> Result<()> {
        let light = |name: &str, position, color, intensity| PointLight {
            name: name.into(),
            position,
            color,
            intensity,
        };
        let (environment, lights) = match preset {
            LightPreset::Studio => (
                [0.08, 0.10, 0.14],
                vec![
                    light("Studio Key", [4.0, -4.0, 6.0], [1.0, 0.95, 0.9], 250.0),
                    light("Studio Fill", [-4.0, -2.0, 3.0], [0.75, 0.85, 1.0], 90.0),
                ],
            ),
            LightPreset::ThreePoint => (
                [0.015, 0.02, 0.03],
                vec![
                    light("Key", [4.0, -4.0, 5.0], [1.0, 0.88, 0.75], 300.0),
                    light("Fill", [-4.0, -2.0, 2.0], [0.65, 0.8, 1.0], 80.0),
                    light("Rim", [1.0, 4.0, 5.0], [1.0; 3], 400.0),
                ],
            ),
            LightPreset::Product => (
                [0.18; 3],
                vec![
                    light("Product Key", [3.0, -4.0, 5.0], [1.0; 3], 350.0),
                    light("Product Fill", [-4.0, -2.0, 3.0], [1.0; 3], 225.0),
                ],
            ),
            LightPreset::Overcast => (
                [0.35, 0.4, 0.5],
                vec![light(
                    "Overcast Sky",
                    [0.0, -1.0, 8.0],
                    [0.9, 0.95, 1.0],
                    100.0,
                )],
            ),
        };
        let mut candidate = self.clone();
        candidate.environment = environment;
        candidate.lights = lights;
        candidate.validate()?;
        *self = candidate;
        Ok(())
    }

    pub fn validate(&self) -> Result<()> {
        if !(1..=4096).contains(&self.width)
            || !(1..=4096).contains(&self.height)
            || !(1..=256).contains(&self.samples)
            || self.max_bounces > 8
            || u64::from(self.width) * u64::from(self.height) * u64::from(self.samples)
                > 268_435_456
        {
            return Err(EzeeError::InvalidArgument("render dimensions must be 1..=4096, samples 1..=256, bounces 0..=8, and total pixel samples <=268435456".into()));
        }
        let finite = |a: &[f32]| a.iter().all(|v| v.is_finite() && v.abs() <= 1.0e8);
        let color = |a: &[f32]| {
            a.iter()
                .all(|v| v.is_finite() && (0.0..=100_000.0).contains(v))
        };
        if !finite(&self.camera.position)
            || !finite(&self.camera.target)
            || !finite(&self.camera.up)
            || !self.camera.fov_degrees.is_finite()
            || !(1.0..=179.0).contains(&self.camera.fov_degrees)
            || !color(&self.environment)
        {
            return Err(EzeeError::InvalidArgument(
                "camera vectors/FOV and environment must be finite and in range".into(),
            ));
        }
        if !self.camera.aperture_radius.is_finite()
            || !(0.0..=1_000_000.0).contains(&self.camera.aperture_radius)
            || !self.camera.focus_distance.is_finite()
            || !(0.0001..=100_000_000.0).contains(&self.camera.focus_distance)
        {
            return Err(EzeeError::InvalidArgument(
                "camera aperture_radius must be finite in [0,1000000] and focus_distance in [0.0001,100000000] scene units".into(),
            ));
        }
        let forward =
            (Vec3::from(self.camera.target) - Vec3::from(self.camera.position)).normalize_or_zero();
        if forward.length_squared() < 0.5
            || forward
                .cross(Vec3::from(self.camera.up).normalize_or_zero())
                .length_squared()
                < 1.0e-8
        {
            return Err(EzeeError::InvalidArgument(
                "camera position, target, and up must form a valid frame".into(),
            ));
        }
        let mut names = BTreeSet::new();
        if self.lights.len() > MAX_POINT_LIGHTS
            || self.lights.iter().any(|l| {
                l.name.trim().is_empty()
                    || l.name.len() > 128
                    || l.name.chars().any(char::is_control)
                    || !names.insert(&l.name)
                    || !finite(&l.position)
                    || !color(&l.color)
                    || !l.intensity.is_finite()
                    || !(0.0..=1.0e8).contains(&l.intensity)
            })
        {
            return Err(EzeeError::InvalidArgument("use at most 32 uniquely named point lights with finite position, nonnegative color and intensity".into()));
        }
        Ok(())
    }
}

#[derive(Default)]
pub struct RenderControl {
    pub cancelled: AtomicBool,
    pub completed_rows: AtomicU32,
    pub completed_frames: AtomicU32,
}

pub const RENDERER_NAME: &str = "ezee-cpu-path-tracer";

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct RenderFrameMetadata {
    pub application_version: &'static str,
    pub schema_version: u32,
    pub platform: &'static str,
    pub renderer: &'static str,
    /// Actual render camera, including lens overrides used for this artifact.
    pub camera: RenderCamera,
    pub frame: f32,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub seed: u64,
    pub triangles: usize,
    pub digest: String,
    pub path: Option<String>,
    pub assets: Vec<crate::AssetDiagnostic>,
}

impl RenderFrameMetadata {
    pub fn from_image(
        scene: &Scene,
        settings: &RenderSettings,
        frame: f32,
        image: &RenderImage,
        path: Option<String>,
    ) -> Self {
        Self {
            application_version: env!("CARGO_PKG_VERSION"),
            schema_version: scene.schema_version,
            platform: std::env::consts::OS,
            renderer: RENDERER_NAME,
            camera: settings.camera.clone(),
            frame,
            width: image.width,
            height: image.height,
            samples: settings.samples,
            seed: settings.seed,
            triangles: image.triangle_count,
            digest: image.digest.clone(),
            path,
            assets: image.assets.clone(),
        }
    }
}

/// Reproducibility metadata for full-float scene-linear RGB beauty output.
/// Kept separate so existing PNG metadata has exactly its previous wire shape.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct LinearRenderFrameMetadata {
    pub application_version: &'static str,
    pub schema_version: u32,
    pub platform: &'static str,
    pub renderer: &'static str,
    pub camera: RenderCamera,
    pub frame: f32,
    pub width: u32,
    pub height: u32,
    pub samples: u32,
    pub seed: u64,
    pub triangles: usize,
    pub digest: String,
    pub path: Option<String>,
    pub assets: Vec<crate::AssetDiagnostic>,
    pub format: &'static str,
    pub color_space: &'static str,
    pub channels: &'static str,
    pub sample_type: &'static str,
    pub alpha: &'static str,
    pub digest_encoding: &'static str,
}

impl LinearRenderFrameMetadata {
    pub fn from_image(
        scene: &Scene,
        settings: &RenderSettings,
        frame: f32,
        image: &LinearRenderImage,
        path: Option<String>,
    ) -> Self {
        Self {
            application_version: env!("CARGO_PKG_VERSION"),
            schema_version: scene.schema_version,
            platform: std::env::consts::OS,
            renderer: RENDERER_NAME,
            camera: settings.camera.clone(),
            frame,
            width: image.width,
            height: image.height,
            samples: settings.samples,
            seed: settings.seed,
            triangles: image.triangle_count,
            digest: image.digest.clone(),
            path,
            assets: image.assets.clone(),
            format: "exr",
            color_space: "scene_linear_srgb",
            channels: "RGB",
            sample_type: "float32",
            alpha: "none_opaque_composited",
            digest_encoding: "row_major_rgb_f32_le",
        }
    }
}

/// Unclipped, untonemapped RGB radiance in scene-linear sRGB/Rec.709 primaries.
/// Pixels are row-major, with the top image row first. Beauty includes the
/// environment and bounded surface compositing; there is no coverage alpha.
pub struct LinearRenderImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<[f32; 3]>,
    /// BLAKE3 of row-major RGB samples encoded as little-endian f32 bytes.
    pub digest: String,
    pub triangle_count: usize,
    pub assets: Vec<crate::AssetDiagnostic>,
}

impl LinearRenderImage {
    /// Allocate an ordinary display preview only when explicitly requested.
    /// Uses exactly the PNG renderer's existing tone map and sRGB byte mapping.
    pub fn to_display_image(&self) -> Result<RenderImage> {
        self.validate_pixels(&RenderControl::default())?;
        let mut output = PngPixels::allocate(self.pixels.len())?;
        for (index, color) in self.pixels.iter().enumerate() {
            output.store(index, Vec3::from(*color));
        }
        let digest = blake3::hash(&output.0).to_hex().to_string();
        Ok(RenderImage {
            width: self.width,
            height: self.height,
            pixels: output.0,
            digest,
            triangle_count: self.triangle_count,
            assets: self.assets.clone(),
        })
    }

    pub fn save_exr(&self, path: impl AsRef<Path>, overwrite: bool) -> Result<()> {
        self.save_exr_with_control(path, overwrite, &RenderControl::default())
    }

    /// Encode, flush and sync into a same-directory temporary file, then
    /// atomically publish after the final cancellation check. A worker with
    /// additional document/publication guards can use `encode_exr` instead.
    pub fn save_exr_with_control(
        &self,
        path: impl AsRef<Path>,
        overwrite: bool,
        control: &RenderControl,
    ) -> Result<()> {
        let path = path.as_ref();
        if !path
            .extension()
            .is_some_and(|value| value.eq_ignore_ascii_case("exr"))
        {
            return Err(EzeeError::InvalidArgument(
                "linear render output must use a .exr extension".into(),
            ));
        }
        check_render_cancelled(control)?;
        if !overwrite && path.exists() {
            return Err(EzeeError::Io(std::io::Error::new(
                std::io::ErrorKind::AlreadyExists,
                "render output already exists; explicit overwrite is required",
            )));
        }
        let parent = path
            .parent()
            .filter(|parent| !parent.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
        self.encode_exr(temporary.as_file_mut(), control)?;
        check_render_cancelled(control)?;
        temporary.flush()?;
        temporary.as_file().sync_all()?;
        check_render_cancelled(control)?;
        if overwrite {
            temporary.persist(path)
        } else {
            temporary.persist_noclobber(path)
        }
        .map_err(|error| EzeeError::Io(error.error))?;
        Ok(())
    }

    /// Write a real, losslessly compressed OpenEXR image to a seekable writer.
    /// The codec reads this image directly and keeps only bounded scanline
    /// blocks, rather than cloning the complete float image. This never syncs
    /// or publishes a destination; the caller owns those publication guards.
    pub fn encode_exr(&self, writer: impl Write + Seek, control: &RenderControl) -> Result<()> {
        use exr::meta::attribute::Chromaticities;
        use exr::prelude::{
            AttributeValue, Encoding, Image, Layer, LayerAttributes, SpecificChannels, Text,
            Vec2 as ExrVec2, WritableImage,
        };
        self.validate_pixels(control)?;
        let mut attributes = LayerAttributes::named("beauty");
        attributes.software_name = Some(Text::from(
            format!("EZEE {} ({RENDERER_NAME})", env!("CARGO_PKG_VERSION")).as_str(),
        ));
        for (name, value) in [
            ("ezeeColorSpace", "scene_linear_srgb"),
            ("ezeeAlphaPolicy", "none_opaque_composited"),
            ("ezeeDigestEncoding", "row_major_rgb_f32_le"),
            ("ezeePixelDigest", self.digest.as_str()),
        ] {
            attributes
                .other
                .insert(Text::from(name), AttributeValue::Text(Text::from(value)));
        }
        let layer = Layer::new(
            (self.width as usize, self.height as usize),
            attributes,
            Encoding::SMALL_LOSSLESS,
            SpecificChannels::rgb(|position: ExrVec2<usize>| {
                let [r, g, b] = self.pixels[position.y() * self.width as usize + position.x()];
                (r, g, b)
            }),
        );
        let mut image = Image::from_layer(layer);
        image.attributes.chromaticities = Some(Chromaticities {
            red: ExrVec2(0.64, 0.33),
            green: ExrVec2(0.30, 0.60),
            blue: ExrVec2(0.15, 0.06),
            white: ExrVec2(0.3127, 0.3290),
        });
        let result = image
            .write()
            .non_parallel()
            .to_buffered(CancellableExrWriter { writer, control });
        check_render_cancelled(control)?;
        result.map_err(|error| EzeeError::Io(std::io::Error::other(error.to_string())))
    }

    fn validate_pixels(&self, control: &RenderControl) -> Result<()> {
        check_render_cancelled(control)?;
        if !(1..=4096).contains(&self.width)
            || !(1..=4096).contains(&self.height)
            || self.pixels.len() != self.width as usize * self.height as usize
        {
            return Err(EzeeError::InvalidArgument(
                "linear render needs dimensions in 1..=4096 and exactly width*height RGB pixels"
                    .into(),
            ));
        }
        for row in self.pixels.chunks(self.width as usize) {
            check_render_cancelled(control)?;
            if row.iter().flatten().any(|sample| !sample.is_finite()) {
                return Err(EzeeError::InvalidArgument(
                    "linear render samples must be finite float32 values".into(),
                ));
            }
        }
        Ok(())
    }
}

struct CancellableExrWriter<'a, W> {
    writer: W,
    control: &'a RenderControl,
}

impl<W> CancellableExrWriter<'_, W> {
    fn check(&self) -> std::io::Result<()> {
        if self.control.cancelled.load(Ordering::Acquire) {
            // Interrupted would permit write_all to retry indefinitely.
            return Err(std::io::Error::other(
                "render cancelled during EXR encoding",
            ));
        }
        Ok(())
    }
}

impl<W: Write> Write for CancellableExrWriter<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.check()?;
        self.writer.write(bytes)
    }

    fn flush(&mut self) -> std::io::Result<()> {
        self.check()?;
        self.writer.flush()
    }
}

impl<W: Seek> Seek for CancellableExrWriter<'_, W> {
    fn seek(&mut self, position: SeekFrom) -> std::io::Result<u64> {
        self.check()?;
        self.writer.seek(position)
    }
}

fn check_render_cancelled(control: &RenderControl) -> Result<()> {
    if control.cancelled.load(Ordering::Acquire) {
        return Err(EzeeError::RenderCancelled);
    }
    Ok(())
}

pub struct RenderImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
    pub digest: String,
    pub triangle_count: usize,
    pub assets: Vec<crate::AssetDiagnostic>,
}
impl RenderImage {
    /// Synced, atomic PNG output. An existing file requires explicit overwrite.
    pub fn save_png(&self, path: impl AsRef<Path>, overwrite: bool) -> Result<()> {
        let path = path.as_ref();
        if !path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("png"))
        {
            return Err(EzeeError::InvalidArgument(
                "render output must use a .png extension".into(),
            ));
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let mut temp = tempfile::NamedTempFile::new_in(parent)?;
        image::codecs::png::PngEncoder::new(temp.as_file_mut())
            .write_image(
                &self.pixels,
                self.width,
                self.height,
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|e| EzeeError::Io(std::io::Error::other(e.to_string())))?;
        temp.flush()?;
        temp.as_file().sync_all()?;
        if overwrite {
            temp.persist(path)
        } else {
            temp.persist_noclobber(path)
        }
        .map_err(|e| EzeeError::Io(e.error))?;
        Ok(())
    }
}

#[derive(Clone)]
struct Triangle {
    p: [Vec3; 3],
    normal: Vec3,
    normals: [Vec3; 3],
    uv: Option<[[f32; 2]; 3]>,
    material: usize,
}
struct Surface {
    albedo: Vec3,
    metallic: f32,
    roughness: f32,
    emission: Vec3,
    ao: f32,
    /// Base-color alpha used by the bounded alpha-mask render contract.
    opacity: f32,
    texture: Option<Arc<TextureImage>>,
    normal_texture: Option<Arc<TextureImage>>,
    height_texture: Option<Arc<TextureImage>>,
    normal_scale: f32,
    height_scale: f32,
    blend_mode: MaterialBlendMode,
    transmission: f32,
}
#[derive(Clone, Copy)]
struct Bounds {
    min: Vec3,
    max: Vec3,
}
impl Bounds {
    fn triangles(t: &[Triangle]) -> Self {
        let mut b = Self {
            min: Vec3::splat(f32::INFINITY),
            max: Vec3::splat(f32::NEG_INFINITY),
        };
        for t in t {
            for p in t.p {
                b.min = b.min.min(p);
                b.max = b.max.max(p);
            }
        }
        b
    }
    fn intersects(&self, o: Vec3, d: Vec3, mut far: f32) -> bool {
        let mut near = 0.0_f32;
        for axis in 0..3 {
            if d[axis].abs() < 1.0e-20 {
                if o[axis] < self.min[axis] || o[axis] > self.max[axis] {
                    return false;
                }
            } else {
                let a = (self.min[axis] - o[axis]) / d[axis];
                let b = (self.max[axis] - o[axis]) / d[axis];
                near = near.max(a.min(b));
                far = far.min(a.max(b));
                if far < near {
                    return false;
                }
            }
        }
        true
    }
}
struct Node {
    bounds: Bounds,
    range: std::ops::Range<usize>,
    children: Option<(usize, usize)>,
}
struct World {
    triangles: Vec<Triangle>,
    nodes: Vec<Node>,
    surfaces: Vec<Surface>,
}
struct Hit {
    distance: f32,
    triangle: usize,
    bary: Vec3,
}

impl World {
    fn build(
        scene: &Scene,
        images: &BTreeMap<(String, TextureColorSpace), Arc<TextureImage>>,
        frame: f32,
    ) -> Result<Self> {
        let mut world = Self {
            triangles: Vec::new(),
            nodes: Vec::new(),
            surfaces: Vec::new(),
        };
        let mut material_ids = BTreeMap::new();
        for (name, m) in &scene.materials_at(frame)? {
            material_ids.insert(name.clone(), world.surfaces.len());
            world.surfaces.push(surface(m, images));
        }
        let clay = world.surfaces.len();
        world.surfaces.push(surface(
            &Material {
                base_color: [0.28, 0.4, 0.47, 1.0],
                ..Material::default()
            },
            images,
        ));
        for object in scene.objects().values().filter(|o| !o.hidden) {
            let mesh = scene.evaluate_object_at(object.id, EvaluationTarget::Render, frame)?;
            let matrix = object.transform_at(frame)?.matrix();
            let normals = matrix.inverse().transpose();
            for t in mesh.triangles_renderable()? {
                let material = t
                    .material_slot
                    .and_then(|slot| object.material_slots.get(slot as usize))
                    .and_then(|name| material_ids.get(name))
                    .or_else(|| {
                        object
                            .material
                            .as_ref()
                            .and_then(|name| material_ids.get(name))
                    })
                    .copied()
                    .unwrap_or(clay);
                let p = t.positions.map(|p| matrix.transform_point3(Vec3::from(p)));
                let normal = normals.transform_vector3(Vec3::from(t.normal)).normalize();
                let corner_normals = t
                    .normals
                    .map(|n| normals.transform_vector3(Vec3::from(n)).normalize());
                if p.iter().any(|p| !p.is_finite())
                    || !normal.is_finite()
                    || corner_normals.iter().any(|normal| !normal.is_finite())
                {
                    return Err(EzeeError::InvalidArgument(
                        "render geometry has a nonfinite world transform".into(),
                    ));
                }
                world.triangles.push(Triangle {
                    p,
                    normal,
                    normals: corner_normals,
                    uv: t.uv0,
                    material,
                });
            }
        }
        if !world.triangles.is_empty() {
            world.build_node(0..world.triangles.len());
        }
        Ok(world)
    }
    fn build_node(&mut self, range: std::ops::Range<usize>) -> usize {
        let bounds = Bounds::triangles(&self.triangles[range.clone()]);
        let index = self.nodes.len();
        self.nodes.push(Node {
            bounds,
            range: range.clone(),
            children: None,
        });
        if range.len() > 4 {
            let extent = bounds.max - bounds.min;
            let axis = if extent.x >= extent.y && extent.x >= extent.z {
                0
            } else if extent.y >= extent.z {
                1
            } else {
                2
            };
            self.triangles[range.clone()].sort_by(|a, b| {
                let a = (a.p[0] + a.p[1] + a.p[2])[axis];
                let b = (b.p[0] + b.p[1] + b.p[2])[axis];
                a.total_cmp(&b)
            });
            let mid = range.start + range.len() / 2;
            let left = self.build_node(range.start..mid);
            let right = self.build_node(mid..range.end);
            self.nodes[index].children = Some((left, right));
        }
        index
    }
    fn hit(&self, o: Vec3, d: Vec3, limit: f32) -> Option<Hit> {
        if self.nodes.is_empty() {
            return None;
        }
        let mut stack = vec![0];
        let mut closest = limit;
        let mut result = None;
        while let Some(i) = stack.pop() {
            let n = &self.nodes[i];
            if !n.bounds.intersects(o, d, closest) {
                continue;
            }
            if let Some((a, b)) = n.children {
                stack.push(b);
                stack.push(a);
            } else {
                for index in n.range.clone() {
                    let surface = &self.surfaces[self.triangles[index].material];
                    if let Some((distance, bary)) = intersect(o, d, &self.triangles[index]) {
                        // Sample coverage at this intersection, rather than
                        // dropping a whole textured triangle from visibility.
                        if surface.coverage(&self.triangles[index], bary) <= 0.0 {
                            continue;
                        }
                        if distance < closest {
                            closest = distance;
                            result = Some(Hit {
                                distance,
                                triangle: index,
                                bary,
                            });
                        }
                    }
                }
            }
        }
        result
    }
    /// Return a deterministic visibility factor for a point light. Opaque and
    /// alpha-mask surfaces block the light; blended surfaces attenuate it by
    /// the same straight-through coverage used by the primary ray path.
    fn shadow_transmittance(&self, mut o: Vec3, d: Vec3, mut limit: f32) -> f32 {
        let mut visibility = 1.0;
        for _ in 0..8 {
            if limit <= 1.0e-5 {
                break;
            }
            let Some(hit) = self.hit(o, d, limit) else {
                break;
            };
            let surface = &self.surfaces[self.triangles[hit.triangle].material];
            if surface.blend_mode != MaterialBlendMode::Blend {
                return 0.0;
            }
            visibility *= 1.0 - surface.coverage(&self.triangles[hit.triangle], hit.bary);
            if visibility <= 1.0e-4 {
                return 0.0;
            }
            let epsilon = (hit.distance * f32::EPSILON * 8.0).max(1.0e-5);
            let advance = hit.distance + epsilon;
            o += d * advance;
            limit -= advance;
        }
        visibility
    }
    fn trace(&self, mut o: Vec3, mut d: Vec3, settings: &RenderSettings, rng: &mut Rng) -> Vec3 {
        let mut radiance = Vec3::ZERO;
        let mut throughput = Vec3::ONE;
        for depth in 0..=settings.max_bounces {
            let Some(hit) = self.hit(o, d, f32::INFINITY) else {
                radiance += throughput * Vec3::from(settings.environment);
                break;
            };
            let t = &self.triangles[hit.triangle];
            let s = &self.surfaces[t.material];
            let surface_weight = s.coverage(t, hit.bary);
            let smooth_normal =
                (t.normals[0] * hit.bary.x + t.normals[1] * hit.bary.y + t.normals[2] * hit.bary.z)
                    .normalize_or_zero();
            let smooth_normal = if smooth_normal.length_squared() < 1.0e-10 {
                t.normal
            } else {
                smooth_normal
            };
            let mut normal = if smooth_normal.dot(d) > 0.0 {
                -smooth_normal
            } else {
                smooth_normal
            };
            let point = o + d * hit.distance;
            let epsilon = (point.abs().max_element() * f32::EPSILON * 8.0).max(1.0e-5);
            let offset = point + normal * epsilon;
            let mut albedo = s.albedo;
            let uv = t.uv.map(|uv| {
                Vec2::from(uv[0]) * hit.bary.x
                    + Vec2::from(uv[1]) * hit.bary.y
                    + Vec2::from(uv[2]) * hit.bary.z
            });
            if let (Some(uv), Some(image)) = (uv, s.texture.as_ref()) {
                let texel = image.sample(uv.to_array());
                albedo *= Vec3::new(texel[0], texel[1], texel[2]);
            }
            if let Some(uv) = uv {
                normal = mapped_normal(
                    normal,
                    t,
                    uv,
                    s.normal_texture.as_ref(),
                    s.height_texture.as_ref(),
                    s.normal_scale,
                    s.height_scale,
                );
            }
            radiance += throughput * s.emission * surface_weight;
            let wo = -d;
            for light in &settings.lights {
                let to_light = Vec3::from(light.position) - point;
                let distance = to_light.length();
                if distance <= epsilon {
                    continue;
                }
                let wi = to_light / distance;
                let nl = normal.dot(wi).max(0.0);
                let visibility = if nl > 0.0 {
                    self.shadow_transmittance(offset, wi, distance - epsilon)
                } else {
                    0.0
                };
                if visibility > 0.0 {
                    let (f, _) = bsdf(normal, wo, wi, albedo, s.metallic, s.roughness);
                    radiance += throughput
                        * f
                        * surface_weight
                        * visibility
                        * Vec3::from(light.color)
                        * (light.intensity * nl / (distance * distance));
                }
            }
            if s.blend_mode == MaterialBlendMode::Blend {
                throughput *= 1.0 - surface_weight;
                if !throughput.is_finite() || throughput.max_element() < 1.0e-7 {
                    break;
                }
                // Bounded straight-through transmission. Refraction remains
                // outside this surface-coverage compositing path.
                if depth == settings.max_bounces {
                    radiance += throughput * Vec3::from(settings.environment);
                    break;
                }
                o = point + d * epsilon;
                continue;
            }
            if depth == settings.max_bounces {
                break;
            }
            let specular_probability = 0.25 + 0.5 * s.metallic;
            let u = rng.next();
            let v = rng.next();
            let wi = if rng.next() < specular_probability {
                let a = s.roughness.powi(2);
                let cos = ((1.0 - u) / (1.0 + (a * a - 1.0) * u)).sqrt();
                let sin = (1.0 - cos * cos).max(0.0).sqrt();
                let h = local(
                    normal,
                    Vec3::new(
                        sin * (std::f32::consts::TAU * v).cos(),
                        sin * (std::f32::consts::TAU * v).sin(),
                        cos,
                    ),
                );
                2.0 * wo.dot(h) * h - wo
            } else {
                let r = u.sqrt();
                let phi = std::f32::consts::TAU * v;
                local(
                    normal,
                    Vec3::new(r * phi.cos(), r * phi.sin(), (1.0 - u).sqrt()),
                )
            };
            let nl = normal.dot(wi);
            if nl <= 0.0 {
                break;
            }
            let (f, pdf) = bsdf(normal, wo, wi, albedo, s.metallic, s.roughness);
            if pdf <= 1.0e-12 {
                break;
            }
            throughput *= f * (nl / pdf) * s.ao;
            if !throughput.is_finite() || throughput.max_element() < 1.0e-7 {
                break;
            }
            o = offset;
            d = wi.normalize();
        }
        radiance
    }
}

fn surface(
    m: &Material,
    images: &BTreeMap<(String, TextureColorSpace), Arc<TextureImage>>,
) -> Surface {
    Surface {
        albedo: Vec3::new(m.base_color[0], m.base_color[1], m.base_color[2]),
        metallic: m.metallic,
        roughness: m.roughness.max(0.045),
        emission: Vec3::from(m.emission_color) * m.emission_strength,
        ao: m.ambient_occlusion,
        opacity: m.base_color[3],
        texture: m
            .base_color_texture
            .as_ref()
            .and_then(|t| images.get(&(t.path.clone(), t.color_space)))
            .cloned(),
        normal_texture: m
            .normal_texture
            .as_ref()
            .and_then(|t| images.get(&(t.path.clone(), t.color_space)))
            .cloned(),
        height_texture: m
            .height_texture
            .as_ref()
            .and_then(|t| images.get(&(t.path.clone(), t.color_space)))
            .cloned(),
        normal_scale: m.normal_scale,
        height_scale: m.height_scale,
        blend_mode: m.blend_mode,
        transmission: m.transmission,
    }
}

impl Surface {
    fn coverage(&self, triangle: &Triangle, bary: Vec3) -> f32 {
        if self.blend_mode == MaterialBlendMode::Opaque {
            return 1.0;
        }
        let sampled_alpha = match (triangle.uv, self.texture.as_ref()) {
            (Some(uv), Some(image)) => {
                let uv = Vec2::from(uv[0]) * bary.x
                    + Vec2::from(uv[1]) * bary.y
                    + Vec2::from(uv[2]) * bary.z;
                image.sample(uv.to_array())[3]
            }
            _ => 1.0,
        };
        let alpha = (self.opacity * sampled_alpha).clamp(0.0, 1.0);
        match self.blend_mode {
            MaterialBlendMode::Blend => alpha * (1.0 - self.transmission),
            MaterialBlendMode::AlphaMask => f32::from(alpha >= 0.5),
            MaterialBlendMode::Opaque => 1.0,
        }
    }
}

fn mapped_normal(
    geometric: Vec3,
    triangle: &Triangle,
    uv: Vec2,
    normal_texture: Option<&Arc<TextureImage>>,
    height_texture: Option<&Arc<TextureImage>>,
    normal_scale: f32,
    height_scale: f32,
) -> Vec3 {
    let Some(uvs) = triangle.uv else {
        return geometric;
    };
    let edge_a = triangle.p[1] - triangle.p[0];
    let edge_b = triangle.p[2] - triangle.p[0];
    let duv_a = Vec2::from(uvs[1]) - Vec2::from(uvs[0]);
    let duv_b = Vec2::from(uvs[2]) - Vec2::from(uvs[0]);
    let determinant = duv_a.x * duv_b.y - duv_a.y * duv_b.x;
    if determinant.abs() < 1.0e-8 {
        return geometric;
    }
    let tangent = (edge_a * duv_b.y - edge_b * duv_a.y) / determinant;
    let tangent = (tangent - geometric * geometric.dot(tangent)).normalize_or_zero();
    if tangent.length_squared() < 1.0e-10 {
        return geometric;
    }
    let bitangent = geometric.cross(tangent).normalize_or_zero();
    let mut map = normal_texture
        .map(|image| {
            let value = image.sample(uv.to_array());
            Vec3::new(value[0], value[1], value[2]) * 2.0 - Vec3::ONE
        })
        .unwrap_or(Vec3::Z);
    map.x *= normal_scale;
    map.y *= normal_scale;
    if let Some(image) = height_texture {
        let step = 0.002;
        let du = image.sample([uv.x + step, uv.y])[0] - image.sample([uv.x - step, uv.y])[0];
        let dv = image.sample([uv.x, uv.y + step])[0] - image.sample([uv.x, uv.y - step])[0];
        map.x -= du * height_scale;
        map.y -= dv * height_scale;
    }
    map.z = map.z.max(1.0e-3);
    (tangent * map.x + bitangent * map.y + geometric * map.z).normalize_or_zero()
}
fn intersect(o: Vec3, d: Vec3, t: &Triangle) -> Option<(f32, Vec3)> {
    let e1 = t.p[1] - t.p[0];
    let e2 = t.p[2] - t.p[0];
    let p = d.cross(e2);
    let det = e1.dot(p);
    if det.abs() < 1.0e-12 {
        return None;
    }
    let inv = 1.0 / det;
    let v = o - t.p[0];
    let u = v.dot(p) * inv;
    if !(0.0..=1.0).contains(&u) {
        return None;
    }
    let q = v.cross(e1);
    let w = d.dot(q) * inv;
    if w < 0.0 || u + w > 1.0 {
        return None;
    }
    let distance = e2.dot(q) * inv;
    (distance > 1.0e-7).then_some((distance, Vec3::new(1.0 - u - w, u, w)))
}
fn local(n: Vec3, v: Vec3) -> Vec3 {
    let tangent = if n.z.abs() < 0.999 {
        Vec3::Z.cross(n).normalize()
    } else {
        Vec3::X.cross(n).normalize()
    };
    tangent * v.x + n.cross(tangent) * v.y + n * v.z
}
/// Cook-Torrance GGX + Lambert, with the matching GGX/cosine mixture PDF.
fn bsdf(n: Vec3, wo: Vec3, wi: Vec3, albedo: Vec3, metallic: f32, roughness: f32) -> (Vec3, f32) {
    let nv = n.dot(wo).max(1.0e-6);
    let nl = n.dot(wi).max(0.0);
    if nl <= 0.0 {
        return (Vec3::ZERO, 0.0);
    }
    let h = (wo + wi).normalize_or_zero();
    let nh = n.dot(h).max(0.0);
    let vh = wo.dot(h).max(1.0e-6);
    let a2 = roughness.powi(4);
    let denom = nh * nh * (a2 - 1.0) + 1.0;
    let distribution = a2 / (std::f32::consts::PI * denom * denom).max(1.0e-12);
    let masking = |cos: f32| 2.0 * cos / (cos + (a2 + (1.0 - a2) * cos * cos).sqrt());
    let fresnel = Vec3::splat(0.04).lerp(albedo, metallic);
    let fresnel = fresnel + (Vec3::ONE - fresnel) * (1.0 - vh).powi(5);
    let specular =
        fresnel * (distribution * masking(nv) * masking(nl) / (4.0 * nv * nl).max(1.0e-12));
    let diffuse = (Vec3::ONE - fresnel) * (1.0 - metallic) * albedo / std::f32::consts::PI;
    let probability = 0.25 + 0.5 * metallic;
    (
        diffuse + specular,
        probability * distribution * nh / (4.0 * vh)
            + (1.0 - probability) * nl / std::f32::consts::PI,
    )
}
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> f32 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 40) as f32 / 16_777_216.0
    }
}

/// Uniform-area disk samples use a separate stream so neither film jitter nor
/// path-bounce samples change when the lens is enabled. The legacy zero-radius
/// branch does not call this function and remains byte-for-byte pinhole.
fn lens_disk(seed: u64) -> Vec2 {
    let mut lens_rng = Rng(seed ^ 0x51ed_270b_9a3d_4c67);
    let radius = lens_rng.next().sqrt();
    let angle = std::f32::consts::TAU * lens_rng.next();
    Vec2::new(angle.cos(), angle.sin()) * radius
}

fn thin_lens_ray(
    origin: Vec3,
    direction: Vec3,
    forward: Vec3,
    right: Vec3,
    up: Vec3,
    camera: &RenderCamera,
    seed: u64,
) -> (Vec3, Vec3) {
    let disk = lens_disk(seed) * camera.aperture_radius;
    let lens_offset = right.as_dvec3() * f64::from(disk.x) + up.as_dvec3() * f64::from(disk.y);
    // Axial distance defines a plane, not a sphere around the pinhole. Use
    // double precision for the relative focus geometry to avoid subtracting
    // nearly equal world coordinates at long camera distances. Orthographic
    // rays have direction=forward and share this construction per film point.
    let direction_d = direction.as_dvec3();
    let focal_offset =
        direction_d * (f64::from(camera.focus_distance) / direction_d.dot(forward.as_dvec3()));
    (
        (origin.as_dvec3() + lens_offset).as_vec3(),
        (focal_offset - lens_offset).normalize().as_vec3(),
    )
}

pub fn render_scene(scene: &Scene, settings: &RenderSettings) -> Result<RenderImage> {
    render_scene_at(scene, settings, scene.current_frame)
}

pub fn render_scene_at(
    scene: &Scene,
    settings: &RenderSettings,
    frame: f32,
) -> Result<RenderImage> {
    render_with_control_at(scene, settings, frame, &RenderControl::default())
}
pub fn render_with_control(
    scene: &Scene,
    settings: &RenderSettings,
    control: &RenderControl,
) -> Result<RenderImage> {
    render_with_control_at(scene, settings, scene.current_frame, control)
}

pub fn render_with_control_at(
    scene: &Scene,
    settings: &RenderSettings,
    frame: f32,
    control: &RenderControl,
) -> Result<RenderImage> {
    render_with_projection_at(
        scene,
        settings,
        frame,
        control,
        RenderProjection::Perspective,
    )
}

/// Projection override for transient views such as the modeling viewport.
/// Saved render settings continue to describe a perspective camera.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)]
pub enum RenderProjection {
    Perspective,
    /// Full vertical extent in world units at every depth.
    Orthographic {
        vertical_span: f32,
    },
}

/// Render a snapshot with a transient projection, without editing the scene or
/// its saved camera. Sampling, materials, lights, and cancellation are shared
/// with the normal perspective render path.
pub fn render_with_projection_at(
    scene: &Scene,
    settings: &RenderSettings,
    frame: f32,
    control: &RenderControl,
    projection: RenderProjection,
) -> Result<RenderImage> {
    let traced = trace_with_pixels::<PngPixels>(scene, settings, frame, control, projection)?;
    let pixels = traced.pixels.0;
    let digest = blake3::hash(&pixels).to_hex().to_string();
    Ok(RenderImage {
        width: settings.width,
        height: settings.height,
        pixels,
        digest,
        triangle_count: traced.triangle_count,
        assets: traced.assets,
    })
}

pub fn render_linear_scene(scene: &Scene, settings: &RenderSettings) -> Result<LinearRenderImage> {
    render_linear_scene_at(scene, settings, scene.current_frame)
}

pub fn render_linear_scene_at(
    scene: &Scene,
    settings: &RenderSettings,
    frame: f32,
) -> Result<LinearRenderImage> {
    render_linear_with_control_at(scene, settings, frame, &RenderControl::default())
}

pub fn render_linear_with_control(
    scene: &Scene,
    settings: &RenderSettings,
    control: &RenderControl,
) -> Result<LinearRenderImage> {
    render_linear_with_control_at(scene, settings, scene.current_frame, control)
}

pub fn render_linear_with_control_at(
    scene: &Scene,
    settings: &RenderSettings,
    frame: f32,
    control: &RenderControl,
) -> Result<LinearRenderImage> {
    render_linear_with_projection_at(
        scene,
        settings,
        frame,
        control,
        RenderProjection::Perspective,
    )
}

pub fn render_linear_with_projection_at(
    scene: &Scene,
    settings: &RenderSettings,
    frame: f32,
    control: &RenderControl,
    projection: RenderProjection,
) -> Result<LinearRenderImage> {
    let traced = trace_with_pixels::<LinearPixels>(scene, settings, frame, control, projection)?;
    let pixels = traced.pixels.0;
    let mut hasher = blake3::Hasher::new();
    for row in pixels.chunks(settings.width as usize) {
        check_render_cancelled(control)?;
        for pixel in row {
            let mut bytes = [0u8; 12];
            for (destination, channel) in bytes.chunks_exact_mut(4).zip(pixel) {
                destination.copy_from_slice(&channel.to_le_bytes());
            }
            hasher.update(&bytes);
        }
    }
    Ok(LinearRenderImage {
        width: settings.width,
        height: settings.height,
        pixels,
        digest: hasher.finalize().to_hex().to_string(),
        triangle_count: traced.triangle_count,
        assets: traced.assets,
    })
}

trait RenderPixels: Sized {
    fn allocate(pixel_count: usize) -> Result<Self>;
    fn store(&mut self, index: usize, color: Vec3);
}

struct PngPixels(Vec<u8>);
struct LinearPixels(Vec<[f32; 3]>);

fn allocate_render_pixels<T: Clone>(count: usize, empty: T) -> Result<Vec<T>> {
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(count).map_err(|_| {
        EzeeError::InvalidArgument("render pixel buffer exceeds available memory".into())
    })?;
    pixels.resize(count, empty);
    Ok(pixels)
}

impl RenderPixels for PngPixels {
    fn allocate(pixel_count: usize) -> Result<Self> {
        Ok(Self(allocate_render_pixels(pixel_count * 4, 0)?))
    }

    fn store(&mut self, index: usize, color: Vec3) {
        let c = color
            .max(Vec3::ZERO)
            .to_array()
            .map(|v| (linear_to_srgb(v / (1.0 + v)).clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
        let i = index * 4;
        self.0[i..i + 4].copy_from_slice(&[c[0], c[1], c[2], 255]);
    }
}

impl RenderPixels for LinearPixels {
    fn allocate(pixel_count: usize) -> Result<Self> {
        Ok(Self(allocate_render_pixels(pixel_count, [0.0; 3])?))
    }

    fn store(&mut self, index: usize, color: Vec3) {
        self.0[index] = color.to_array();
    }
}

struct TracedPixels<P> {
    pixels: P,
    triangle_count: usize,
    assets: Vec<crate::AssetDiagnostic>,
}

fn trace_with_pixels<P: RenderPixels>(
    scene: &Scene,
    settings: &RenderSettings,
    frame: f32,
    control: &RenderControl,
    projection: RenderProjection,
) -> Result<TracedPixels<P>> {
    settings.validate()?;
    if let RenderProjection::Orthographic { vertical_span } = projection {
        if !vertical_span.is_finite() || vertical_span <= 0.0 || vertical_span > 1.0e15 {
            return Err(EzeeError::InvalidArgument(
                "orthographic vertical_span must be finite and in (0, 1e15]".into(),
            ));
        }
    }
    scene.validate()?;
    if !frame.is_finite() || !(0.0..=1_000_000.0).contains(&frame) {
        return Err(EzeeError::InvalidArgument(
            "animation frame is out of range".into(),
        ));
    }
    control.completed_rows.store(0, Ordering::Relaxed);
    if control.cancelled.load(Ordering::Relaxed) {
        return Err(EzeeError::RenderCancelled);
    }
    let assets = scene.load_assets();
    let world = World::build(scene, &assets.images, frame)?;
    let o = Vec3::from(settings.camera.position);
    let forward = (Vec3::from(settings.camera.target) - o).normalize();
    let right = forward.cross(Vec3::from(settings.camera.up)).normalize();
    let up = right.cross(forward);
    let half = match projection {
        RenderProjection::Perspective => (settings.camera.fov_degrees.to_radians() * 0.5).tan(),
        RenderProjection::Orthographic { vertical_span } => vertical_span * 0.5,
    };
    let aspect = settings.width as f32 / settings.height as f32;
    let mut pixels = P::allocate(settings.width as usize * settings.height as usize)?;
    for y in 0..settings.height {
        for x in 0..settings.width {
            if control.cancelled.load(Ordering::Relaxed) {
                return Err(EzeeError::RenderCancelled);
            }
            let mut color = Vec3::ZERO;
            for sample in 0..settings.samples {
                if control.cancelled.load(Ordering::Relaxed) {
                    return Err(EzeeError::RenderCancelled);
                }
                let sample_seed = settings.seed
                    ^ (u64::from(y) * u64::from(settings.width) + u64::from(x))
                        .wrapping_mul(0xd6e8_feb8_6659_fd93)
                    ^ u64::from(sample).wrapping_mul(0xa076_1d64_78bd_642f);
                let mut rng = Rng(sample_seed);
                let sx =
                    ((x as f32 + rng.next()) / settings.width as f32 * 2.0 - 1.0) * half * aspect;
                let sy = (1.0 - (y as f32 + rng.next()) / settings.height as f32 * 2.0) * half;
                let (origin, direction) = match projection {
                    RenderProjection::Perspective => {
                        (o, (forward + right * sx + up * sy).normalize())
                    }
                    RenderProjection::Orthographic { .. } => (o + right * sx + up * sy, forward),
                };
                let (origin, direction) = if settings.camera.aperture_radius > 0.0 {
                    thin_lens_ray(
                        origin,
                        direction,
                        forward,
                        right,
                        up,
                        &settings.camera,
                        sample_seed,
                    )
                } else {
                    (origin, direction)
                };
                if !origin.is_finite() || !direction.is_finite() {
                    return Err(EzeeError::InvalidArgument(
                        "render camera ray overflowed".into(),
                    ));
                }
                color += world.trace(origin, direction, settings, &mut rng);
            }
            color /= settings.samples as f32;
            if !color.is_finite() {
                return Err(EzeeError::InvalidArgument(
                    "render radiance overflowed; reduce light/emission values".into(),
                ));
            }
            pixels.store((y * settings.width + x) as usize, color);
        }
        control.completed_rows.store(y + 1, Ordering::Relaxed);
    }
    Ok(TracedPixels {
        pixels,
        triangle_count: world.triangles.len(),
        assets: assets.diagnostics,
    })
}

/// Render every frame in the inclusive sequence `start + n * step` while
/// while handing each image to the caller immediately. This avoids retaining
/// an entire animation in memory and keeps each PNG independently atomic when
/// the callback writes it to disk.
pub fn render_frame_range<F>(
    scene: &Scene,
    settings: &RenderSettings,
    start: f32,
    end: f32,
    step: f32,
    control: &RenderControl,
    mut emit: F,
) -> Result<Vec<RenderFrameMetadata>>
where
    F: FnMut(f32, &RenderImage) -> Result<String>,
{
    if !start.is_finite()
        || !end.is_finite()
        || !step.is_finite()
        || start < 0.0
        || end < start
        || end > 1_000_000.0
        || step <= 0.0
    {
        return Err(EzeeError::InvalidArgument(
            "frame range needs finite start/end in [0,1000000], end >= start, and a positive step"
                .into(),
        ));
    }
    let intervals = ((end - start) / step).floor();
    if !intervals.is_finite() || intervals >= 10_000.0 {
        return Err(EzeeError::InvalidArgument(
            "frame range is limited to 10000 frames per request".into(),
        ));
    }
    let count = intervals as u32 + 1;
    control.completed_frames.store(0, Ordering::Relaxed);
    let mut results = Vec::with_capacity(count as usize);
    for index in 0..count {
        if control.cancelled.load(Ordering::Relaxed) {
            return Err(EzeeError::RenderCancelled);
        }
        let frame = start + step * index as f32;
        if frame > end + 1.0e-5 {
            break;
        }
        let image = render_with_control_at(scene, settings, frame, control)?;
        let path = emit(frame, &image)?;
        results.push(RenderFrameMetadata::from_image(
            scene,
            settings,
            frame,
            &image,
            Some(path),
        ));
        control
            .completed_frames
            .store((index + 1).min(count), Ordering::Relaxed);
    }
    Ok(results)
}

/// Linear counterpart to `render_frame_range`. Only one RGB float image is
/// retained at a time; the callback owns encoding and output publication.
pub fn render_linear_frame_range<F>(
    scene: &Scene,
    settings: &RenderSettings,
    start: f32,
    end: f32,
    step: f32,
    control: &RenderControl,
    mut emit: F,
) -> Result<Vec<LinearRenderFrameMetadata>>
where
    F: FnMut(f32, &LinearRenderImage) -> Result<String>,
{
    if !start.is_finite()
        || !end.is_finite()
        || !step.is_finite()
        || start < 0.0
        || end < start
        || end > 1_000_000.0
        || step <= 0.0
    {
        return Err(EzeeError::InvalidArgument(
            "frame range needs finite start/end in [0,1000000], end >= start, and a positive step"
                .into(),
        ));
    }
    let intervals = ((end - start) / step).floor();
    if !intervals.is_finite() || intervals >= 10_000.0 {
        return Err(EzeeError::InvalidArgument(
            "frame range is limited to 10000 frames per request".into(),
        ));
    }
    let count = intervals as u32 + 1;
    control.completed_frames.store(0, Ordering::Relaxed);
    let mut results = Vec::with_capacity(count as usize);
    for index in 0..count {
        check_render_cancelled(control)?;
        let frame = start + step * index as f32;
        if frame > end + 1.0e-5 {
            break;
        }
        let image = render_linear_with_control_at(scene, settings, frame, control)?;
        let path = emit(frame, &image)?;
        results.push(LinearRenderFrameMetadata::from_image(
            scene,
            settings,
            frame,
            &image,
            Some(path),
        ));
        control
            .completed_frames
            .store((index + 1).min(count), Ordering::Relaxed);
    }
    Ok(results)
}

#[cfg(test)]
mod depth_of_field_math_tests {
    use super::*;

    #[test]
    fn depth_of_field_disk_is_uniform_in_area_and_separate_from_path_rng() {
        let mut mean = Vec2::ZERO;
        let mut radius_squared = 0.0;
        for seed in 0..16_384 {
            let disk = lens_disk(seed);
            assert!(disk.length_squared() <= 1.000001);
            assert_eq!(disk, lens_disk(seed));
            mean += disk;
            radius_squared += disk.length_squared();
        }
        mean /= 16_384.0;
        radius_squared /= 16_384.0;
        assert!(mean.length() < 0.02);
        assert!((radius_squared - 0.5).abs() < 0.02);
        let mut film_rng = Rng(42);
        let expected = [film_rng.next(), film_rng.next(), film_rng.next()];
        let mut film_rng = Rng(42);
        let first = film_rng.next();
        lens_disk(42);
        assert_eq!([first, film_rng.next(), film_rng.next()], expected);
    }

    #[test]
    fn depth_of_field_oblique_rays_meet_axial_focus_plane_in_rotated_frame() {
        let camera = RenderCamera {
            aperture_radius: 0.8,
            focus_distance: 7.0,
            ..Default::default()
        };
        let origin = Vec3::from(camera.position);
        let forward = (Vec3::from(camera.target) - origin).normalize();
        let right = forward.cross(Vec3::from(camera.up)).normalize();
        let up = right.cross(forward);
        for (sx, sy) in [(0.0, 0.0), (1.3, -0.9), (-1.7, 0.4)] {
            let pinhole = (forward + right * sx + up * sy).normalize();
            let expected = origin.as_dvec3()
                + pinhole.as_dvec3()
                    * (f64::from(camera.focus_distance)
                        / pinhole.as_dvec3().dot(forward.as_dvec3()));
            for seed in [0, 1, 42, u64::MAX] {
                let (lens_origin, direction) =
                    thin_lens_ray(origin, pinhole, forward, right, up, &camera, seed);
                let lens_offset = lens_origin - origin;
                assert!(lens_offset.dot(forward).abs() < 2e-6);
                assert!(lens_offset.length() <= camera.aperture_radius + 1e-6);
                assert!((direction.length() - 1.0).abs() < 1e-6);
                let t = (f64::from(camera.focus_distance)
                    - lens_offset.as_dvec3().dot(forward.as_dvec3()))
                    / direction.as_dvec3().dot(forward.as_dvec3());
                let focused = lens_origin.as_dvec3() + direction.as_dvec3() * t;
                assert!(
                    focused.abs_diff_eq(expected, 3e-6),
                    "off-axis focus drift: {focused:?} / {expected:?}"
                );
            }
        }
        // The transient orthographic path focuses each parallel film ray on
        // its own location on the same perpendicular plane.
        let shifted = origin + right * 1.2 + up * 0.4;
        let (lens_origin, direction) =
            thin_lens_ray(shifted, forward, forward, right, up, &camera, 42);
        let t =
            (camera.focus_distance - (lens_origin - shifted).dot(forward)) / direction.dot(forward);
        assert!((lens_origin + direction * t)
            .abs_diff_eq(shifted + forward * camera.focus_distance, 3e-6));
    }
}
