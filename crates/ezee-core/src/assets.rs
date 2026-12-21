use crate::{srgb_to_linear, EzeeError, ObjectId, Result, Scene, TextureRef};
use image::{codecs::png::PngEncoder, ImageEncoder, ImageFormat, ImageReader, Limits};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs::File,
    io::{Cursor, Read},
    path::Path,
    sync::Arc,
};

pub const MAX_TEXTURE_DIMENSION: u32 = 4096;
pub(crate) const MAX_TEXTURE_FILE_BYTES: u64 = 32 * 1024 * 1024;
pub(crate) const MAX_DECODED_ASSET_BYTES: usize = 256 * 1024 * 1024;
pub(crate) const MAX_MANAGED_IMAGES: usize = 4096;
/// URI-like namespace reserved for content-addressed payloads. The slash
/// form remains a normal external project-relative directory for legacy files.
pub const MANAGED_IMAGE_PREFIX: &str = "ezee-managed://";

/// Portable, immutable PNG payload. Only the base64 is serialized; bounded
/// decoding and digest calculation happen once when it enters the document.
/// Keeping this in Contents makes asset import participate in undo and replay.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct ManagedImage {
    #[serde(serialize_with = "serialize_managed_png")]
    #[schemars(with = "String", length(max = 44739244))]
    png_base64: Arc<str>,
    #[serde(skip)]
    image: Arc<TextureImage>,
    #[serde(skip)]
    encoded_bytes: usize,
}

fn serialize_managed_png<S: serde::Serializer>(
    value: &Arc<str>,
    serializer: S,
) -> std::result::Result<S::Ok, S::Error> {
    serializer.serialize_str(value)
}

impl PartialEq for ManagedImage {
    fn eq(&self, other: &Self) -> bool {
        self.png_base64 == other.png_base64
    }
}

impl<'de> Deserialize<'de> for ManagedImage {
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Payload {
            png_base64: String,
        }
        let payload = Payload::deserialize(deserializer)?;
        if payload.png_base64.len() > (MAX_TEXTURE_FILE_BYTES as usize).div_ceil(3) * 4 {
            return Err(serde::de::Error::custom(
                "managed PNG exceeds the 32 MiB budget",
            ));
        }
        let bytes =
            crate::gltf::decode_base64(&payload.png_base64).map_err(serde::de::Error::custom)?;
        if image::guess_format(&bytes).ok() != Some(ImageFormat::Png) {
            return Err(serde::de::Error::custom(
                "managed image payload must be PNG",
            ));
        }
        let image = decode_texture_bytes(&bytes, TextureColorSpace::Srgb, MAX_DECODED_ASSET_BYTES)
            .map_err(|(_, message)| serde::de::Error::custom(message))?;
        Ok(Self {
            png_base64: payload.png_base64.into(),
            image: Arc::new(image),
            encoded_bytes: bytes.len(),
        })
    }
}

impl ManagedImage {
    /// Convert glTF's top-left UV convention to the native bottom-left
    /// convention without changing the authored coordinates.
    pub(crate) fn from_gltf_bytes(bytes: &[u8]) -> Result<Self> {
        let source = decode_texture_bytes(bytes, TextureColorSpace::Srgb, MAX_DECODED_ASSET_BYTES)
            .map_err(|(_, message)| EzeeError::InvalidArgument(message))?;
        let mut rgba = image::RgbaImage::from_raw(source.width, source.height, source.rgba)
            .ok_or_else(|| EzeeError::InvalidArgument("invalid image dimensions".into()))?;
        image::imageops::flip_vertical_in_place(&mut rgba);
        let mut png = Vec::new();
        PngEncoder::new(&mut png)
            .write_image(
                rgba.as_raw(),
                rgba.width(),
                rgba.height(),
                image::ExtendedColorType::Rgba8,
            )
            .map_err(|error| {
                EzeeError::InvalidArgument(format!("managed PNG encoding failed: {error}"))
            })?;
        if png.len() as u64 > MAX_TEXTURE_FILE_BYTES {
            return Err(EzeeError::InvalidArgument(
                "managed PNG exceeds the 32 MiB budget".into(),
            ));
        }
        let image = TextureImage {
            width: rgba.width(),
            height: rgba.height(),
            rgba: rgba.into_raw(),
            color_space: TextureColorSpace::Srgb,
            digest: blake3::hash(&png).to_hex().to_string(),
        };
        Ok(Self {
            png_base64: crate::gltf::base64(&png).into(),
            image: Arc::new(image),
            encoded_bytes: png.len(),
        })
    }

    pub fn key(&self) -> String {
        format!("{MANAGED_IMAGE_PREFIX}{}.png", self.image.digest)
    }

    pub(crate) fn decoded_bytes(&self) -> usize {
        self.image.rgba.len()
    }
    pub(crate) fn encoded_bytes(&self) -> usize {
        self.encoded_bytes
    }
}

pub(crate) fn validate_managed_images(images: &BTreeMap<String, ManagedImage>) -> Result<()> {
    if images.len() > MAX_MANAGED_IMAGES {
        return Err(EzeeError::InvalidArgument(
            "at most 4096 managed images are supported".into(),
        ));
    }
    let mut encoded = 0_usize;
    let mut decoded = 0_usize;
    for (key, image) in images {
        if key != &image.key() {
            return Err(EzeeError::InvalidArgument(
                "managed image key must match its PNG content digest".into(),
            ));
        }
        encoded = encoded.saturating_add(image.encoded_bytes());
        decoded = decoded.saturating_add(image.decoded_bytes());
        if encoded > MAX_TEXTURE_FILE_BYTES as usize || decoded > MAX_DECODED_ASSET_BYTES {
            return Err(EzeeError::InvalidArgument(
                "managed images exceed the 32 MiB PNG or 256 MiB decoded budget".into(),
            ));
        }
    }
    Ok(())
}

/// Validate the cumulative budget while deserializing, before a large map can
/// retain an unbounded number of individually valid decoded PNGs.
pub(crate) fn deserialize_managed_images<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> std::result::Result<BTreeMap<String, ManagedImage>, D::Error> {
    struct ImagesVisitor;
    impl<'de> serde::de::Visitor<'de> for ImagesVisitor {
        type Value = BTreeMap<String, ManagedImage>;
        fn expecting(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            formatter.write_str("a bounded map of content-addressed managed PNGs")
        }
        fn visit_map<A: serde::de::MapAccess<'de>>(
            self,
            mut map: A,
        ) -> std::result::Result<Self::Value, A::Error> {
            let mut images = BTreeMap::new();
            while let Some((key, image)) = map.next_entry::<String, ManagedImage>()? {
                if images.insert(key, image).is_some() {
                    return Err(serde::de::Error::custom("duplicate managed image key"));
                }
                validate_managed_images(&images).map_err(serde::de::Error::custom)?;
            }
            Ok(images)
        }
    }
    deserializer.deserialize_map(ImagesVisitor)
}

#[derive(
    Clone,
    Copy,
    Debug,
    Default,
    PartialEq,
    Eq,
    PartialOrd,
    Ord,
    Serialize,
    Deserialize,
    schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum TextureColorSpace {
    #[default]
    Srgb,
    Linear,
}

#[derive(Clone, Debug)]
pub struct TextureImage {
    pub width: u32,
    pub height: u32,
    /// Top-left-first, RGBA8 bytes in the declared color space.
    pub rgba: Vec<u8>,
    pub color_space: TextureColorSpace,
    pub digest: String,
}

impl TextureImage {
    /// Repeat/bilinear sampling in linear light. UV (0,0) is bottom-left.
    /// RGB follows the declared color space; alpha is always linear coverage.
    pub fn sample(&self, uv: [f32; 2]) -> [f32; 4] {
        if uv.iter().any(|v| !v.is_finite())
            || self.width == 0
            || self.height == 0
            || self.width > MAX_TEXTURE_DIMENSION
            || self.height > MAX_TEXTURE_DIMENSION
            || self.rgba.len() != self.width as usize * self.height as usize * 4
        {
            return [1.0; 4];
        }
        let x = uv[0].rem_euclid(1.0) * self.width as f32 - 0.5;
        let y = (1.0 - uv[1].rem_euclid(1.0)) * self.height as f32 - 0.5;
        let ix = x.floor() as i32;
        let iy = y.floor() as i32;
        let tx = x - x.floor();
        let ty = y - y.floor();
        let pixel = |a: i32, b: i32| {
            let index = ((b.rem_euclid(self.height as i32) as u32 * self.width
                + a.rem_euclid(self.width as i32) as u32)
                * 4) as usize;
            let mut color = [0.0; 4];
            for (i, channel) in color.iter_mut().enumerate() {
                let value = f32::from(self.rgba[index + i]) / 255.0;
                *channel = if i < 3 && self.color_space == TextureColorSpace::Srgb {
                    srgb_to_linear(value)
                } else {
                    value
                };
            }
            color
        };
        let a = pixel(ix, iy);
        let b = pixel(ix + 1, iy);
        let c = pixel(ix, iy + 1);
        let d = pixel(ix + 1, iy + 1);
        std::array::from_fn(|i| {
            (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty
        })
    }
}

#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
pub struct AssetDiagnostic {
    pub material: String,
    pub path: String,
    pub color_space: TextureColorSpace,
    pub status: &'static str,
    pub message: Option<String>,
    pub dimensions: Option<[u32; 2]>,
    pub content_digest: Option<String>,
    pub object_ids: Vec<ObjectId>,
    pub objects_without_complete_uv0: Vec<ObjectId>,
}

#[derive(Default)]
pub struct LoadedAssets {
    pub images: BTreeMap<(String, TextureColorSpace), Arc<TextureImage>>,
    pub diagnostics: Vec<AssetDiagnostic>,
}

impl Scene {
    /// Resolve immutable managed images first, then read external dependencies.
    /// External edits never affect revisions/digests; managed PNGs are document
    /// content and work before the first save.
    pub fn load_assets(&self) -> LoadedAssets {
        let root = self.project_path().and_then(Path::parent);
        let mut assets = LoadedAssets::default();
        let mut reads = BTreeMap::new();
        let mut remaining = MAX_DECODED_ASSET_BYTES;
        for material in self.materials().values() {
            for texture in [
                material.base_color_texture.as_ref(),
                material.normal_texture.as_ref(),
                material.height_texture.as_ref(),
            ]
            .into_iter()
            .flatten()
            {
                let key = (texture.path.clone(), texture.color_space);
                let result = reads.entry(key.clone()).or_insert_with(|| {
                    if let Some(managed) = self.managed_images().get(&texture.path) {
                        if managed.decoded_bytes() > remaining {
                            return Err((
                                "budget_exceeded",
                                "texture would exceed the 256 MiB decoded asset budget".into(),
                            ));
                        }
                        remaining -= managed.decoded_bytes();
                        return if texture.color_space == TextureColorSpace::Srgb {
                            Ok(managed.image.clone())
                        } else {
                            let mut image = (*managed.image).clone();
                            image.color_space = texture.color_space;
                            Ok(Arc::new(image))
                        };
                    }
                    root.ok_or_else(|| {
                        (
                            "unresolved",
                            "save the project before resolving textures".to_string(),
                        )
                    })
                    .and_then(|root| load_texture(root, texture, remaining))
                    .map(|image| {
                        remaining -= image.rgba.len();
                        Arc::new(image)
                    })
                });
                let users: Vec<_> = self
                    .objects()
                    .values()
                    .filter(|o| {
                        o.material.as_deref() == Some(&material.name)
                            || o.material_slots.iter().any(|slot| slot == &material.name)
                    })
                    .collect();
                let missing_uv = users
                    .iter()
                    .filter(|o| o.mesh.uv0.len() != o.mesh.faces.len())
                    .map(|o| o.id)
                    .collect();
                let (status, message, dimensions, digest) = match result {
                    Ok(image) => {
                        assets.images.entry(key).or_insert_with(|| image.clone());
                        (
                            "ready",
                            None,
                            Some([image.width, image.height]),
                            Some(image.digest.clone()),
                        )
                    }
                    Err((status, message)) => (*status, Some(message.clone()), None, None),
                };
                assets.diagnostics.push(AssetDiagnostic {
                    material: material.name.clone(),
                    path: texture.path.clone(),
                    color_space: texture.color_space,
                    status,
                    message,
                    dimensions,
                    content_digest: digest,
                    object_ids: users.iter().map(|o| o.id).collect(),
                    objects_without_complete_uv0: missing_uv,
                });
            }
        }
        assets
    }
}

type AssetResult<T> = std::result::Result<T, (&'static str, String)>;

fn load_texture(root: &Path, texture: &TextureRef, remaining: usize) -> AssetResult<TextureImage> {
    texture
        .validate()
        .map_err(|e| ("invalid_path", e.to_string()))?;
    let root = root
        .canonicalize()
        .map_err(|e| ("missing", e.to_string()))?;
    let path = root
        .join(&texture.path)
        .canonicalize()
        .map_err(|e| ("missing", e.to_string()))?;
    if !path.starts_with(&root) {
        return Err((
            "outside_project",
            "texture resolves outside the project directory".into(),
        ));
    }
    let file = File::open(path).map_err(|e| ("missing", e.to_string()))?;
    let mut bytes = Vec::new();
    file.take(MAX_TEXTURE_FILE_BYTES + 1)
        .read_to_end(&mut bytes)
        .map_err(|e| ("unreadable", e.to_string()))?;
    if bytes.len() as u64 > MAX_TEXTURE_FILE_BYTES {
        return Err((
            "too_large",
            "texture exceeds the 32 MiB compressed-file limit".into(),
        ));
    }
    decode_texture_bytes(&bytes, texture.color_space, remaining)
}

pub(crate) fn decode_texture_bytes(
    bytes: &[u8],
    color_space: TextureColorSpace,
    remaining: usize,
) -> AssetResult<TextureImage> {
    if bytes.len() as u64 > MAX_TEXTURE_FILE_BYTES {
        return Err((
            "too_large",
            "texture exceeds the 32 MiB compressed-file limit".into(),
        ));
    }
    let mut reader = ImageReader::new(Cursor::new(bytes))
        .with_guessed_format()
        .map_err(|e| ("decode_error", e.to_string()))?;
    if !matches!(reader.format(), Some(ImageFormat::Png | ImageFormat::Jpeg)) {
        return Err((
            "unsupported_format",
            "base-color textures currently support PNG and JPEG".into(),
        ));
    }
    let mut preflight_limits = Limits::default();
    preflight_limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(preflight_limits);
    let format = reader.format().expect("supported format");
    let (width, height) = reader
        .into_dimensions()
        .map_err(|e| ("decode_error", e.to_string()))?;
    if width > MAX_TEXTURE_DIMENSION || height > MAX_TEXTURE_DIMENSION {
        return Err((
            "too_large",
            "texture exceeds the 4096-pixel dimension limit".into(),
        ));
    }
    if width as usize * height as usize * 4 > remaining {
        return Err((
            "budget_exceeded",
            "texture would exceed the 256 MiB decoded asset budget".into(),
        ));
    }
    reader = ImageReader::with_format(Cursor::new(bytes), format);
    let mut limits = Limits::default();
    limits.max_image_width = Some(MAX_TEXTURE_DIMENSION);
    limits.max_image_height = Some(MAX_TEXTURE_DIMENSION);
    limits.max_alloc = Some(128 * 1024 * 1024);
    reader.limits(limits);
    let image = reader
        .decode()
        .map_err(|e| ("decode_error", e.to_string()))?
        .into_rgba8();
    Ok(TextureImage {
        width: image.width(),
        height: image.height(),
        rgba: image.into_raw(),
        color_space,
        digest: blake3::hash(bytes).to_hex().to_string(),
    })
}
