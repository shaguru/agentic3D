//! File-format routing without changing legacy display pixels or PNG metadata.
use crate::{
    EzeeError, LinearRenderFrameMetadata, RenderControl, RenderFrameMetadata, RenderSettings,
    Result, Scene,
};
use serde::{Deserialize, Serialize};
use std::path::Path;

#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub enum RenderOutputFormat {
    #[default]
    Png,
    Exr,
}

impl RenderOutputFormat {
    pub fn from_path(path: &Path) -> Result<Self> {
        match path
            .extension()
            .and_then(|s| s.to_str())
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("png") => Ok(Self::Png),
            Some("exr") => Ok(Self::Exr),
            _ => Err(EzeeError::InvalidArgument(
                "render output must use .png or .exr".into(),
            )),
        }
    }

    pub fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Exr => "exr",
        }
    }
}

/// PNG keeps its exact legacy fields; EXR explicitly describes linear samples.
#[derive(Clone, Debug, Serialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum RenderOutputMetadata {
    Png(RenderFrameMetadata),
    Exr(LinearRenderFrameMetadata),
}

impl RenderOutputMetadata {
    pub fn path(&self) -> Option<&str> {
        match self {
            Self::Png(m) => m.path.as_deref(),
            Self::Exr(m) => m.path.as_deref(),
        }
    }
}

pub fn render_to_path_at(
    scene: &Scene,
    settings: &RenderSettings,
    frame: f32,
    path: &Path,
    overwrite: bool,
    control: &RenderControl,
) -> Result<RenderOutputMetadata> {
    match RenderOutputFormat::from_path(path)? {
        RenderOutputFormat::Png => {
            let image = crate::render_with_control_at(scene, settings, frame, control)?;
            image.save_png(path, overwrite)?;
            Ok(RenderOutputMetadata::Png(RenderFrameMetadata::from_image(
                scene,
                settings,
                frame,
                &image,
                Some(path.to_string_lossy().into_owned()),
            )))
        }
        RenderOutputFormat::Exr => {
            let image = crate::render_linear_with_control_at(scene, settings, frame, control)?;
            image.save_exr_with_control(path, overwrite, control)?;
            Ok(RenderOutputMetadata::Exr(
                LinearRenderFrameMetadata::from_image(
                    scene,
                    settings,
                    frame,
                    &image,
                    Some(path.to_string_lossy().into_owned()),
                ),
            ))
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub fn render_range_to_directory(
    scene: &Scene,
    settings: &RenderSettings,
    start: f32,
    end: f32,
    step: f32,
    output_dir: &Path,
    format: RenderOutputFormat,
    overwrite: bool,
    control: &RenderControl,
) -> Result<Vec<RenderOutputMetadata>> {
    let mut index = 0_u32;
    match format {
        RenderOutputFormat::Png => {
            crate::render_frame_range(scene, settings, start, end, step, control, |_, image| {
                let path = output_dir.join(format!("frame_{index:06}.png"));
                index += 1;
                image.save_png(&path, overwrite)?;
                Ok(path.to_string_lossy().into_owned())
            })
            .map(|rows| rows.into_iter().map(RenderOutputMetadata::Png).collect())
        }
        RenderOutputFormat::Exr => crate::render_linear_frame_range(
            scene,
            settings,
            start,
            end,
            step,
            control,
            |_, image| {
                let path = output_dir.join(format!("frame_{index:06}.exr"));
                index += 1;
                image.save_exr_with_control(&path, overwrite, control)?;
                Ok(path.to_string_lossy().into_owned())
            },
        )
        .map(|rows| rows.into_iter().map(RenderOutputMetadata::Exr).collect()),
    }
}
