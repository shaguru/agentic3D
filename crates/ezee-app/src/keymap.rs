use eframe::egui::{self, InputState, Key, Modifiers, PointerButton};
use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeSet,
    fs,
    io::{self, Write},
    path::Path,
    sync::OnceLock,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    AddBoolean,
    CreatePrimitive,
    FillHoles,
    Triangulate,
    Quadrangulate,
    Knife,
    BoxSelect,
    LassoSelect,
    CircleSelect,
    PaintSelect,
    SelectionThrough,
    CrossingSelection,
    ShortestPath,
    SelectAll,
    SelectNone,
    SelectInvert,
    SelectGrow,
    SelectShrink,
    SelectLinked,
    SelectBoundary,
    SelectLoop,
    SelectRing,

    Select,
    Move,
    Rotate,
    Scale,
    ToggleMode,
    VertexMode,
    EdgeMode,
    FaceMode,
    Frame,
    FrameAll,
    ToggleProjection,
    ViewTop,
    ViewBottom,
    ViewFront,
    ViewBack,
    ViewLeft,
    ViewRight,
    ViewCamera,
    ViewUser,
    Delete,
    Undo,
    Redo,
    RepeatLast,
    Save,
    Extrude,
    Inset,
    LoopCut,
    EdgeSlide,
    Bevel,
    Dissolve,
    DetachFaces,
    AttachObjects,
    FreezeTransforms,
    ResetTransforms,
    Bridge,
    Weld,
    Diagnostics,
}

impl Action {
    pub const fn registry_name(self) -> &'static str {
        match self {
            Self::AddBoolean => "ui.add_boolean",
            Self::CreatePrimitive => "ui.create_primitive",
            Self::FillHoles => "ui.fill_holes",
            Self::Triangulate => "ui.triangulate_faces",
            Self::Quadrangulate => "ui.quadrangulate_faces",
            Self::Knife => "ui.knife",
            Self::BoxSelect => "ui.box_select",
            Self::LassoSelect => "ui.lasso_select",
            Self::CircleSelect => "ui.circle_select",
            Self::PaintSelect => "ui.paint_select",
            Self::SelectionThrough => "ui.selection_through",
            Self::CrossingSelection => "ui.crossing_selection",
            Self::ShortestPath => "ui.shortest_path",
            Self::SelectAll => "ui.select_all_components",
            Self::SelectNone => "ui.select_no_components",
            Self::SelectInvert => "ui.invert_components",
            Self::SelectGrow => "ui.grow_components",
            Self::SelectShrink => "ui.shrink_components",
            Self::SelectLinked => "ui.linked_components",
            Self::SelectBoundary => "ui.boundary_components",
            Self::SelectLoop => "ui.loop_components",
            Self::SelectRing => "ui.ring_components",

            Self::Diagnostics => "ui.diagnostics",
            Self::Select => "ui.select",
            Self::Move => "ui.move",
            Self::Rotate => "ui.rotate",
            Self::Scale => "ui.scale",
            Self::ToggleMode => "ui.toggle_mode",
            Self::VertexMode => "ui.vertex_mode",
            Self::EdgeMode => "ui.edge_mode",
            Self::FaceMode => "ui.face_mode",
            Self::Frame => "ui.frame_selected",
            Self::FrameAll => "ui.frame_all",
            Self::ToggleProjection => "ui.toggle_projection",
            Self::ViewTop => "ui.view_top",
            Self::ViewBottom => "ui.view_bottom",
            Self::ViewFront => "ui.view_front",
            Self::ViewBack => "ui.view_back",
            Self::ViewLeft => "ui.view_left",
            Self::ViewRight => "ui.view_right",
            Self::ViewCamera => "ui.view_camera",
            Self::ViewUser => "ui.view_user",
            Self::Delete => "ui.delete",
            Self::Undo => "ui.undo",
            Self::Redo => "ui.redo",
            Self::RepeatLast => "ui.repeat_last",
            Self::Save => "ui.save",
            Self::Extrude => "ui.extrude",
            Self::Inset => "ui.inset",
            Self::LoopCut => "ui.loop_cut",
            Self::EdgeSlide => "ui.edge_slide",
            Self::Bevel => "ui.bevel",
            Self::Dissolve => "ui.dissolve",
            Self::DetachFaces => "ui.detach_faces",
            Self::AttachObjects => "ui.attach_objects",
            Self::FreezeTransforms => "ui.freeze_transforms",
            Self::ResetTransforms => "ui.reset_transforms",
            Self::Bridge => "ui.bridge",
            Self::Weld => "ui.weld",
        }
    }

    pub fn from_registry_name(name: &str) -> Option<Self> {
        match name {
            "ui.add_boolean" => Some(Self::AddBoolean),
            "ui.create_primitive" => Some(Self::CreatePrimitive),
            "ui.fill_holes" => Some(Self::FillHoles),
            "ui.triangulate_faces" => Some(Self::Triangulate),
            "ui.quadrangulate_faces" => Some(Self::Quadrangulate),
            "ui.knife" => Some(Self::Knife),
            "ui.box_select" => Some(Self::BoxSelect),
            "ui.lasso_select" => Some(Self::LassoSelect),
            "ui.circle_select" => Some(Self::CircleSelect),
            "ui.paint_select" => Some(Self::PaintSelect),
            "ui.selection_through" => Some(Self::SelectionThrough),
            "ui.crossing_selection" => Some(Self::CrossingSelection),
            "ui.shortest_path" => Some(Self::ShortestPath),
            "ui.select_all_components" => Some(Self::SelectAll),
            "ui.select_no_components" => Some(Self::SelectNone),
            "ui.invert_components" => Some(Self::SelectInvert),
            "ui.grow_components" => Some(Self::SelectGrow),
            "ui.shrink_components" => Some(Self::SelectShrink),
            "ui.linked_components" => Some(Self::SelectLinked),
            "ui.boundary_components" => Some(Self::SelectBoundary),
            "ui.loop_components" => Some(Self::SelectLoop),
            "ui.ring_components" => Some(Self::SelectRing),

            "ui.diagnostics" => Some(Self::Diagnostics),
            "ui.select" => Some(Self::Select),
            "ui.move" => Some(Self::Move),
            "ui.rotate" => Some(Self::Rotate),
            "ui.scale" => Some(Self::Scale),
            "ui.toggle_mode" => Some(Self::ToggleMode),
            "ui.vertex_mode" => Some(Self::VertexMode),
            "ui.edge_mode" => Some(Self::EdgeMode),
            "ui.face_mode" => Some(Self::FaceMode),
            "ui.frame_selected" => Some(Self::Frame),
            "ui.frame_all" => Some(Self::FrameAll),
            "ui.toggle_projection" => Some(Self::ToggleProjection),
            "ui.view_top" => Some(Self::ViewTop),
            "ui.view_bottom" => Some(Self::ViewBottom),
            "ui.view_front" => Some(Self::ViewFront),
            "ui.view_back" => Some(Self::ViewBack),
            "ui.view_left" => Some(Self::ViewLeft),
            "ui.view_right" => Some(Self::ViewRight),
            "ui.view_camera" => Some(Self::ViewCamera),
            "ui.view_user" => Some(Self::ViewUser),
            "ui.delete" => Some(Self::Delete),
            "ui.undo" => Some(Self::Undo),
            "ui.redo" => Some(Self::Redo),
            "ui.repeat_last" => Some(Self::RepeatLast),
            "ui.save" => Some(Self::Save),
            "ui.extrude" => Some(Self::Extrude),
            "ui.inset" => Some(Self::Inset),
            "ui.loop_cut" => Some(Self::LoopCut),
            "ui.edge_slide" => Some(Self::EdgeSlide),
            "ui.bevel" => Some(Self::Bevel),
            "ui.dissolve" => Some(Self::Dissolve),
            "ui.detach_faces" => Some(Self::DetachFaces),
            "ui.attach_objects" => Some(Self::AttachObjects),
            "ui.freeze_transforms" => Some(Self::FreezeTransforms),
            "ui.reset_transforms" => Some(Self::ResetTransforms),
            "ui.bridge" => Some(Self::Bridge),
            "ui.weld" => Some(Self::Weld),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ActionEntry {
    pub action: Action,
    pub label: &'static str,
    pub description: &'static str,
}

pub fn action_catalog() -> &'static [ActionEntry] {
    static CATALOG: OnceLock<Vec<ActionEntry>> = OnceLock::new();
    CATALOG
        .get_or_init(|| {
            [
                Action::AddBoolean,
                Action::CreatePrimitive,
                Action::FillHoles,
                Action::Triangulate,
                Action::Quadrangulate,
                Action::Knife,
                Action::BoxSelect,
                Action::LassoSelect,
                Action::CircleSelect,
                Action::PaintSelect,
                Action::SelectionThrough,
                Action::CrossingSelection,
                Action::ShortestPath,
                Action::SelectAll,
                Action::SelectNone,
                Action::SelectInvert,
                Action::SelectGrow,
                Action::SelectShrink,
                Action::SelectLinked,
                Action::SelectBoundary,
                Action::SelectLoop,
                Action::SelectRing,
                Action::Diagnostics,
                Action::Select,
                Action::Move,
                Action::Rotate,
                Action::Scale,
                Action::ToggleMode,
                Action::VertexMode,
                Action::EdgeMode,
                Action::FaceMode,
                Action::Frame,
                Action::FrameAll,
                Action::ToggleProjection,
                Action::ViewTop,
                Action::ViewBottom,
                Action::ViewFront,
                Action::ViewBack,
                Action::ViewLeft,
                Action::ViewRight,
                Action::ViewCamera,
                Action::ViewUser,
                Action::Delete,
                Action::Undo,
                Action::Redo,
                Action::RepeatLast,
                Action::Save,
                Action::Extrude,
                Action::Inset,
                Action::LoopCut,
                Action::EdgeSlide,
                Action::Bevel,
                Action::Dissolve,
                Action::DetachFaces,
                Action::AttachObjects,
                Action::FreezeTransforms,
                Action::ResetTransforms,
                Action::Bridge,
                Action::Weld,
            ]
            .into_iter()
            .map(|action| {
                let descriptor = ezee_core::action_descriptor(action.registry_name())
                    .expect("native action must have a core registry descriptor");
                ActionEntry {
                    action,
                    label: descriptor.label,
                    description: descriptor.description,
                }
            })
            .collect()
        })
        .as_slice()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub key: String,
    pub action: Action,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub context: Option<String>,
}

/// Contexts understood by the keymap resolver. `mesh` is the broad component
/// family used by the shipped presets; `mesh_component` is its more specific
/// child for imported project bindings.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BindingContext {
    Any,
    Object,
    Mesh,
    MeshComponent,
    Uv,
    Animation,
    Node,
    Material,
    TextField,
    ViewportNavigation,
}

impl BindingContext {
    #[cfg(test)]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Any => "any",
            Self::Object => "object",
            Self::Mesh => "mesh",
            Self::MeshComponent => "mesh_component",
            Self::Uv => "uv",
            Self::Animation => "animation",
            Self::Node => "node",
            Self::Material => "material",
            Self::TextField => "text_field",
            Self::ViewportNavigation => "viewport_navigation",
        }
    }

    fn parse(context: Option<&str>) -> Result<Self, String> {
        let context = context.unwrap_or("any");
        match context {
            "any" => Ok(Self::Any),
            "object" => Ok(Self::Object),
            "mesh" => Ok(Self::Mesh),
            "mesh_component" => Ok(Self::MeshComponent),
            "uv" => Ok(Self::Uv),
            "animation" => Ok(Self::Animation),
            "node" => Ok(Self::Node),
            "material" => Ok(Self::Material),
            "text_field" => Ok(Self::TextField),
            "viewport_navigation" => Ok(Self::ViewportNavigation),
            other => Err(format!(
                "unsupported binding context {other:?}; expected any, object, mesh, mesh_component, uv, animation, node, material, text_field, or viewport_navigation"
            )),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MouseGesture {
    pub button: MouseButton,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
}

impl MouseGesture {
    pub const fn new(button: MouseButton, ctrl: bool, shift: bool, alt: bool) -> Self {
        Self {
            button,
            ctrl,
            shift,
            alt,
        }
    }

    pub fn matches(&self, button: PointerButton, modifiers: Modifiers) -> bool {
        self.button.to_pointer_button() == button
            && self.ctrl == modifiers.ctrl
            && self.shift == modifiers.shift
            && self.alt == modifiers.alt
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MouseButton {
    Primary,
    Middle,
    Secondary,
}

impl MouseButton {
    pub const fn to_pointer_button(self) -> PointerButton {
        match self {
            Self::Primary => PointerButton::Primary,
            Self::Middle => PointerButton::Middle,
            Self::Secondary => PointerButton::Secondary,
        }
    }

    pub const fn label(self) -> &'static str {
        match self {
            Self::Primary => "Primary / Left",
            Self::Middle => "Middle",
            Self::Secondary => "Secondary / Right",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MouseNavigationConfig {
    pub orbit: MouseGesture,
    pub pan: MouseGesture,
    #[serde(default)]
    pub invert_wheel: bool,
}

/// Pointer/hold bindings are portable profile data.  The viewport can choose
/// how to dispatch them, while the exchange validator guarantees that a
/// double-click, wheel direction, or hold cannot be ambiguous in a profile.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PointerTrigger {
    Button,
    WheelUp,
    WheelDown,
    DoubleClick,
    ToolHold,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PointerBinding {
    pub trigger: PointerTrigger,
    pub action: Action,
    #[serde(default)]
    pub button: Option<MouseButton>,
    /// A key is only valid for `tool_hold`; pointer buttons use `button`.
    #[serde(default)]
    pub key: Option<String>,
    #[serde(default)]
    pub hold_ms: Option<u16>,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub context: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerBindingConflict {
    pub first: usize,
    pub second: usize,
}

impl MouseNavigationConfig {
    pub const fn new(orbit: MouseGesture, pan: MouseGesture) -> Self {
        Self {
            orbit,
            pan,
            invert_wheel: false,
        }
    }

    pub fn preset(name: &str) -> Option<Self> {
        let config = match name {
            "max" => Self::new(
                MouseGesture::new(MouseButton::Middle, false, false, true),
                MouseGesture::new(MouseButton::Middle, false, false, false),
            ),
            "maya" => Self::new(
                MouseGesture::new(MouseButton::Primary, false, false, true),
                MouseGesture::new(MouseButton::Middle, false, false, true),
            ),
            "blender" | "ezee" => Self::new(
                MouseGesture::new(MouseButton::Middle, false, false, false),
                MouseGesture::new(MouseButton::Middle, false, true, false),
            ),
            _ => return None,
        };
        Some(config)
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.orbit == self.pan {
            return Err("mouse orbit and pan gestures must be distinct".into());
        }
        Ok(())
    }
}

impl Default for MouseNavigationConfig {
    fn default() -> Self {
        Self::preset("blender").expect("built-in Blender mouse navigation is valid")
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Profile {
    pub name: String,
    pub navigation: String,
    #[serde(default = "default_mouse_navigation")]
    pub mouse_navigation: String,
    /// Optional portable override. When absent, `mouse_navigation` names one
    /// of the shipped Max/Blender/Maya/EZEE mappings.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mouse_navigation_config: Option<MouseNavigationConfig>,
    pub bindings: Vec<Binding>,
    /// Optional portable pointer gestures. Built-in profiles keep this empty
    /// for backwards-compatible JSON; custom button/wheel/hold rows round-trip
    /// through the exchange format.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pointer_bindings: Vec<PointerBinding>,
    #[serde(default = "default_profile_version")]
    pub version: u32,
    #[serde(default = "default_selection_semantics")]
    pub selection_semantics: String,
    #[serde(default = "default_tool_activation")]
    pub tool_activation: String,
    #[serde(default = "default_conflict_policy")]
    pub conflict_policy: String,
}

/// Portable effective profiles for the supported key-only shortcut editor.
/// Chords, contexts, actions and navigation policy are checked against the
/// shipped profile before an import can change the user's settings.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeymapFile {
    pub schema_version: u32,
    pub profiles: Vec<Profile>,
}

impl KeymapFile {
    pub fn new(profiles: &[Profile]) -> Self {
        Self {
            schema_version: 1,
            profiles: profiles.to_vec(),
        }
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("unsupported keymap exchange version".into());
        }
        if self.profiles.is_empty() || self.profiles.len() > 4 {
            return Err("keymap file must contain between one and four profiles".into());
        }
        let mut navigations = BTreeSet::new();
        for profile in &self.profiles {
            if !["max", "blender", "maya", "ezee"].contains(&profile.navigation.as_str()) {
                return Err(format!(
                    "unsupported keymap profile {:?}",
                    profile.navigation
                ));
            }
            if profile.name.trim().is_empty()
                || profile.mouse_navigation.trim().is_empty()
                || profile.selection_semantics.trim().is_empty()
                || profile.tool_activation.trim().is_empty()
                || profile.conflict_policy.trim().is_empty()
            {
                return Err(format!(
                    "keymap profile {:?} has an empty descriptive field",
                    profile.name
                ));
            }
            if profile.mouse_navigation_config.is_none()
                && MouseNavigationConfig::preset(&profile.mouse_navigation).is_none()
            {
                return Err(format!(
                    "unsupported mouse navigation profile {:?}",
                    profile.mouse_navigation
                ));
            }
            if let Some(config) = &profile.mouse_navigation_config {
                config
                    .validate()
                    .map_err(|error| format!("mouse navigation in {:?}: {error}", profile.name))?;
            }
            if !navigations.insert(profile.navigation.clone()) {
                return Err(format!("duplicate keymap profile {:?}", profile.navigation));
            }
            if profile.version != 1 {
                return Err(format!(
                    "unsupported keymap profile version in {:?}",
                    profile.name
                ));
            }
            for binding in &profile.bindings {
                validate_binding_context(binding.context.as_deref())
                    .map_err(|error| format!("binding in {:?}: {error}", profile.name))?;
                if !binding.key.is_empty() && Key::from_name(&binding.key).is_none() {
                    return Err(format!(
                        "unknown key {:?} in {:?}",
                        binding.key, profile.name
                    ));
                }
                if !action_catalog()
                    .iter()
                    .any(|entry| entry.action == binding.action)
                {
                    return Err(format!("unknown action in {:?}", profile.name));
                }
            }
            validate_pointer_bindings(&profile.pointer_bindings, &profile.name)?;
            if let Some(conflict) = conflicts(profile).first() {
                return Err(format!(
                    "conflicting bindings in {:?} at rows {} and {}",
                    profile.name, conflict.first, conflict.second
                ));
            }
        }
        merge_import(&presets(), &self.profiles)?;
        Ok(())
    }
}

/// Replace only the imported profiles. Return a complete disposable candidate;
/// never partially apply a file containing an invalid later profile.
pub fn merge_import(current: &[Profile], imported: &[Profile]) -> Result<Vec<Profile>, String> {
    let mut candidate = current.to_vec();
    for incoming in imported {
        let target = candidate
            .iter_mut()
            .find(|profile| profile.navigation == incoming.navigation)
            .ok_or_else(|| format!("unknown profile {:?}", incoming.navigation))?;
        if incoming.name != target.name
            || incoming.version != target.version
            || incoming.mouse_navigation != target.mouse_navigation
            || incoming.selection_semantics != target.selection_semantics
            || incoming.tool_activation != target.tool_activation
            || incoming.conflict_policy != target.conflict_policy
            || incoming.bindings.len() != target.bindings.len()
        {
            return Err(format!(
                "Profile {:?} changes preset structure; only shortcut key names may change",
                incoming.name
            ));
        }
        let mut matched = BTreeSet::new();
        for binding in &incoming.bindings {
            validate_binding_context(binding.context.as_deref())
                .map_err(|error| format!("Profile {:?}: {error}", incoming.name))?;
            let identity = BindingOverride::from_binding(binding);
            let Some((index, effective)) = target
                .bindings
                .iter_mut()
                .enumerate()
                .find(|(_, existing)| identity.matches(existing))
            else {
                return Err(format!(
                    "Profile {:?} changes an action, modifier chord, or context",
                    incoming.name
                ));
            };
            if !matched.insert(index) {
                return Err(format!("Profile {:?} duplicates a binding", incoming.name));
            }
            effective.key = canonical_key(&binding.key)
                .ok_or_else(|| format!("unknown key {:?}", binding.key))?;
        }
        validate_pointer_bindings(&incoming.pointer_bindings, &incoming.name)?;
        if incoming.mouse_navigation_config.is_none()
            && MouseNavigationConfig::preset(&incoming.mouse_navigation).is_none()
        {
            return Err(format!(
                "Profile {:?} has an unsupported mouse navigation mapping {:?}",
                incoming.name, incoming.mouse_navigation
            ));
        }
        if let Some(config) = &incoming.mouse_navigation_config {
            config
                .validate()
                .map_err(|error| format!("Profile {:?}: {error}", incoming.name))?;
        }
        target.mouse_navigation = incoming.mouse_navigation.clone();
        target.mouse_navigation_config = incoming.mouse_navigation_config.clone();
        target.pointer_bindings = incoming.pointer_bindings.clone();
        if !conflicts(target).is_empty() {
            return Err(format!(
                "Profile {:?} contains conflicting shortcuts",
                incoming.name
            ));
        }
    }
    Ok(candidate)
}

pub fn export_file(path: &Path, profiles: &[Profile]) -> io::Result<()> {
    let file = KeymapFile::new(profiles);
    file.validate()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidInput, error))?;
    let parent = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut tmp = tempfile::NamedTempFile::new_in(parent)?;
    tmp.write_all(&serde_json::to_vec_pretty(&file).map_err(io::Error::other)?)?;
    tmp.as_file().sync_all()?;
    if path.exists() {
        let mut backup = path.as_os_str().to_os_string();
        backup.push(".bak");
        fs::copy(path, Path::new(&backup))?;
    }
    tmp.persist(path).map_err(|error| error.error)?;
    Ok(())
}

pub fn import_file(path: &Path) -> io::Result<Vec<Profile>> {
    let bytes = fs::read(path)?;
    let file: KeymapFile = serde_json::from_slice(&bytes).map_err(io::Error::other)?;
    file.validate()
        .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
    Ok(file.profiles)
}

fn default_profile_version() -> u32 {
    1
}

fn default_mouse_navigation() -> String {
    "blender".into()
}

fn default_selection_semantics() -> String {
    "contextual_component_mode".into()
}

fn default_tool_activation() -> String {
    "shortcut_or_search".into()
}

fn default_conflict_policy() -> String {
    "reject_and_explain".into()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BindingOverride {
    pub action: Action,
    pub key: String,
    #[serde(default)]
    pub ctrl: bool,
    #[serde(default)]
    pub shift: bool,
    #[serde(default)]
    pub alt: bool,
    #[serde(default)]
    pub context: Option<String>,
}

impl BindingOverride {
    pub fn from_binding(binding: &Binding) -> Self {
        Self {
            action: binding.action,
            key: binding.key.clone(),
            ctrl: binding.ctrl,
            shift: binding.shift,
            alt: binding.alt,
            context: binding.context.clone(),
        }
    }

    fn matches(&self, binding: &Binding) -> bool {
        self.action == binding.action
            && self.ctrl == binding.ctrl
            && self.shift == binding.shift
            && self.alt == binding.alt
            && normalized_context(self.context.as_deref())
                == normalized_context(binding.context.as_deref())
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BindingConflict {
    pub first: usize,
    pub second: usize,
}

pub fn apply_overrides(profile: &mut Profile, overrides: &[BindingOverride]) -> Result<(), String> {
    let mut candidate = profile.clone();
    for override_binding in overrides {
        validate_binding_context(override_binding.context.as_deref())?;
        let key = canonical_key(&override_binding.key)
            .ok_or_else(|| format!("unknown key {:?}", override_binding.key))?;
        let Some(binding) = candidate
            .bindings
            .iter_mut()
            .find(|binding| override_binding.matches(binding))
        else {
            return Err(format!(
                "override does not match a binding in {}",
                profile.name
            ));
        };
        binding.key = key;
    }
    *profile = candidate;
    Ok(())
}

pub fn canonical_key(input: &str) -> Option<String> {
    let trimmed = input.trim();
    if trimmed.is_empty() {
        return Some(String::new());
    }
    let lower = trimmed.to_ascii_lowercase();
    let normalized = match lower.as_str() {
        "tab" => "Tab".into(),
        "delete" => "Delete".into(),
        "home" => "Home".into(),
        "end" => "End".into(),
        "insert" => "Insert".into(),
        "escape" | "esc" => "Escape".into(),
        "enter" | "return" => "Enter".into(),
        "backspace" => "Backspace".into(),
        "space" => "Space".into(),
        "left" | "arrowleft" => "ArrowLeft".into(),
        "right" | "arrowright" => "ArrowRight".into(),
        "up" | "arrowup" => "ArrowUp".into(),
        "down" | "arrowdown" => "ArrowDown".into(),
        value if value.len() == 1 && value.as_bytes()[0].is_ascii_digit() => value.into(),
        value if value.len() == 1 && value.as_bytes()[0].is_ascii_alphabetic() => {
            value.to_ascii_uppercase()
        }
        value
            if value.strip_prefix('f').is_some_and(|digits| {
                !digits.is_empty() && digits.chars().all(|digit| digit.is_ascii_digit())
            }) =>
        {
            value.to_ascii_uppercase()
        }
        value
            if value.strip_prefix("num").is_some_and(|digits| {
                !digits.is_empty() && digits.chars().all(|digit| digit.is_ascii_digit())
            }) =>
        {
            let digits = &value[3..];
            digits.into()
        }
        _ => return None,
    };
    Key::from_name(&normalized).map(|_| normalized)
}

pub fn overrides_against(base: &Profile, effective: &Profile) -> Vec<BindingOverride> {
    effective
        .bindings
        .iter()
        .filter_map(|binding| {
            base.bindings
                .iter()
                .find(|candidate| {
                    binding.action == candidate.action
                        && binding.ctrl == candidate.ctrl
                        && binding.shift == candidate.shift
                        && binding.alt == candidate.alt
                        && normalized_context(binding.context.as_deref())
                            == normalized_context(candidate.context.as_deref())
                })
                .filter(|candidate| candidate.key != binding.key)
                .map(|_| BindingOverride::from_binding(binding))
        })
        .collect()
}

pub fn conflicts(profile: &Profile) -> Vec<BindingConflict> {
    let mut conflicts = Vec::new();
    for (first, left) in profile.bindings.iter().enumerate() {
        if left.key.is_empty() {
            continue;
        }
        for (second, right) in profile.bindings.iter().enumerate().skip(first + 1) {
            if right.key == left.key
                && right.ctrl == left.ctrl
                && right.shift == left.shift
                && right.alt == left.alt
                && contexts_overlap(right.context.as_deref(), left.context.as_deref())
            {
                conflicts.push(BindingConflict { first, second });
            }
        }
    }
    conflicts
}

pub fn pointer_conflicts(bindings: &[PointerBinding]) -> Vec<PointerBindingConflict> {
    let mut conflicts = Vec::new();
    for (first, left) in bindings.iter().enumerate() {
        for (second, right) in bindings.iter().enumerate().skip(first + 1) {
            if pointer_identity(left) == pointer_identity(right)
                && contexts_overlap(left.context.as_deref(), right.context.as_deref())
            {
                conflicts.push(PointerBindingConflict { first, second });
            }
        }
    }
    conflicts
}

fn pointer_identity(
    binding: &PointerBinding,
) -> (
    PointerTrigger,
    Option<MouseButton>,
    Option<String>,
    Option<u16>,
    bool,
    bool,
    bool,
) {
    (
        binding.trigger,
        binding.button,
        binding
            .key
            .as_ref()
            .map(|key| key.trim().to_ascii_lowercase()),
        binding.hold_ms,
        binding.ctrl,
        binding.shift,
        binding.alt,
    )
}

fn validate_pointer_bindings(
    bindings: &[PointerBinding],
    profile_name: &str,
) -> Result<(), String> {
    if bindings.len() > 128 {
        return Err(format!(
            "Profile {profile_name:?} has more than 128 pointer bindings"
        ));
    }
    for binding in bindings {
        validate_binding_context(binding.context.as_deref())
            .map_err(|error| format!("Profile {profile_name:?} pointer binding: {error}"))?;
        if !action_catalog()
            .iter()
            .any(|entry| entry.action == binding.action)
        {
            return Err(format!(
                "Profile {profile_name:?} pointer binding has an unknown action"
            ));
        }
        match binding.trigger {
            PointerTrigger::Button | PointerTrigger::DoubleClick => {
                if binding.button.is_none() || binding.key.is_some() || binding.hold_ms.is_some() {
                    return Err(format!(
                        "Profile {profile_name:?} {:?} requires a button and no key/hold duration",
                        binding.trigger
                    ));
                }
            }
            PointerTrigger::WheelUp | PointerTrigger::WheelDown => {
                if binding.button.is_some() || binding.key.is_some() || binding.hold_ms.is_some() {
                    return Err(format!(
                        "Profile {profile_name:?} {:?} uses only modifiers and context",
                        binding.trigger
                    ));
                }
            }
            PointerTrigger::ToolHold => {
                let has_button = binding.button.is_some();
                let has_key = binding
                    .key
                    .as_deref()
                    .is_some_and(|key| !key.trim().is_empty());
                if has_button == has_key {
                    return Err(format!(
                        "Profile {profile_name:?} tool_hold requires exactly one button or key"
                    ));
                }
                let Some(hold_ms) = binding.hold_ms else {
                    return Err(format!(
                        "Profile {profile_name:?} tool_hold requires hold_ms between 50 and 5000"
                    ));
                };
                if !(50..=5000).contains(&hold_ms) {
                    return Err(format!(
                        "Profile {profile_name:?} tool_hold requires hold_ms between 50 and 5000"
                    ));
                }
                if let Some(key) = &binding.key {
                    if canonical_key(key).is_none() {
                        return Err(format!(
                            "Profile {profile_name:?} tool_hold has unknown key {key:?}"
                        ));
                    }
                }
            }
        }
    }
    if let Some(conflict) = pointer_conflicts(bindings).first() {
        return Err(format!(
            "Profile {profile_name:?} has conflicting pointer bindings at rows {} and {}",
            conflict.first, conflict.second
        ));
    }
    Ok(())
}

fn normalized_context(context: Option<&str>) -> &str {
    match context {
        None | Some("any") => "any",
        Some(context) => context,
    }
}

/// Validate the exchange vocabulary. `None` and `any` both mean a global
/// binding; the other names identify panel or viewport scopes. Keeping this
/// check at the exchange boundary prevents a typo such as `meshes` from
/// silently creating a binding that can never be reached.
fn validate_binding_context(context: Option<&str>) -> Result<(), String> {
    let Some(context) = context else {
        return Ok(());
    };
    if context.trim() != context {
        return Err(format!(
            "binding context {context:?} must not have surrounding whitespace"
        ));
    }
    BindingContext::parse(Some(context)).map(|_| ())
}

fn contexts_overlap(left: Option<&str>, right: Option<&str>) -> bool {
    let left = BindingContext::parse(left).unwrap_or(BindingContext::Any);
    let right = BindingContext::parse(right).unwrap_or(BindingContext::Any);
    left == right
        || left == BindingContext::Any
        || right == BindingContext::Any
        || (left == BindingContext::Mesh && right == BindingContext::MeshComponent)
        || (left == BindingContext::MeshComponent && right == BindingContext::Mesh)
}

impl Profile {
    pub fn resolved_mouse_navigation(&self) -> MouseNavigationConfig {
        self.mouse_navigation_config
            .clone()
            .or_else(|| MouseNavigationConfig::preset(&self.mouse_navigation))
            .unwrap_or_default()
    }

    /// Edit only the viewport mouse gestures. Keyboard bindings remain in the
    /// separate shortcut editor and are never changed by this control.
    pub fn mouse_navigation_controls(&mut self, ui: &mut egui::Ui) -> bool {
        let before = self.resolved_mouse_navigation();
        let mut draft = before.clone();
        ui.collapsing("Mouse navigation", |ui| {
            ui.small("These gestures are independent of keyboard shortcuts.");
            gesture_controls(ui, "Orbit", &mut draft.orbit);
            gesture_controls(ui, "Pan", &mut draft.pan);
            ui.checkbox(&mut draft.invert_wheel, "Invert wheel zoom");
            if let Err(error) = draft.validate() {
                ui.colored_label(egui::Color32::LIGHT_RED, error);
            }
        });
        if draft.validate().is_ok() && draft != before {
            self.mouse_navigation_config = Some(draft);
            true
        } else {
            false
        }
    }

    pub fn action(&self, input: &InputState, mesh_mode: bool) -> Option<Action> {
        self.action_in_context(
            input,
            if mesh_mode {
                BindingContext::Mesh
            } else {
                BindingContext::Object
            },
        )
    }

    pub fn action_in_context(
        &self,
        input: &InputState,
        active_context: BindingContext,
    ) -> Option<Action> {
        // InputState::modifiers describes the end of the frame. A fast Ctrl+B
        // can arrive with Ctrl already released by then. Use each unconsumed
        // key-down's own modifiers; consumed widget input is absent from events.
        input.events.iter().find_map(|event| {
            let egui::Event::Key {
                key,
                modifiers,
                pressed: true,
                ..
            } = event
            else {
                return None;
            };
            self.bindings.iter().find_map(|binding| {
                if modifiers.ctrl != binding.ctrl
                    || modifiers.shift != binding.shift
                    || modifiers.alt != binding.alt
                    || modifiers.mac_cmd
                    || Key::from_name(&binding.key) != Some(*key)
                {
                    return None;
                }
                let context = BindingContext::parse(binding.context.as_deref()).ok()?;
                (context == BindingContext::Any
                    || context == active_context
                    || (context == BindingContext::Mesh
                        && active_context == BindingContext::MeshComponent))
                    .then_some(binding.action)
            })
        })
    }

    pub fn shortcut_text(&self, action: Action) -> String {
        let mut shortcuts = self
            .bindings
            .iter()
            .filter(|binding| binding.action == action)
            .map(binding_text)
            .collect::<Vec<_>>();
        shortcuts.sort();
        shortcuts.dedup();
        shortcuts.join(", ")
    }
}

fn gesture_controls(ui: &mut egui::Ui, label: &str, gesture: &mut MouseGesture) {
    ui.horizontal(|ui| {
        ui.label(label);
        egui::ComboBox::from_id_salt(("mouse-gesture-button", label))
            .selected_text(gesture.button.label())
            .show_ui(ui, |ui| {
                for button in [
                    MouseButton::Primary,
                    MouseButton::Middle,
                    MouseButton::Secondary,
                ] {
                    ui.selectable_value(&mut gesture.button, button, button.label());
                }
            });
        ui.checkbox(&mut gesture.alt, "Alt");
        ui.checkbox(&mut gesture.shift, "Shift");
        ui.checkbox(&mut gesture.ctrl, "Ctrl");
    });
}

fn binding_text(binding: &Binding) -> String {
    if binding.key.is_empty() {
        return "Unbound".into();
    }
    let mut text = String::new();
    if binding.ctrl {
        text.push_str("Ctrl+");
    }
    if binding.shift {
        text.push_str("Shift+");
    }
    if binding.alt {
        text.push_str("Alt+");
    }
    text.push_str(&binding.key);
    if binding
        .context
        .as_deref()
        .is_some_and(|context| context != "any")
    {
        text.push_str(" [mesh]");
    }
    text
}

pub fn action_matches(entry: ActionEntry, query: &str) -> bool {
    let query = query.trim().to_lowercase();
    query.is_empty()
        || entry.label.to_lowercase().contains(&query)
        || entry.description.to_lowercase().contains(&query)
}
pub fn presets() -> Vec<Profile> {
    let mut profiles: Vec<Profile> =
        serde_json::from_str(include_str!("../../../assets/keymaps/presets.json"))
            .expect("built-in keymaps are valid JSON");
    for profile in &mut profiles {
        profile.mouse_navigation_config = Some(
            MouseNavigationConfig::preset(&profile.mouse_navigation)
                .expect("built-in keymaps must use a supported mouse navigation preset"),
        );
    }
    assert!(
        profiles.iter().all(|profile| profile.version == 1
            && !profile.mouse_navigation.is_empty()
            && !profile.selection_semantics.is_empty()
            && !profile.tool_activation.is_empty()
            && !profile.conflict_policy.is_empty()),
        "built-in keymaps must use the supported profile schema"
    );
    profiles
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn repeat_last_shortcut_is_shared_by_all_profiles_and_round_trips_without_using_f3() {
        for profile in presets() {
            assert!(conflicts(&profile).is_empty(), "{}", profile.name);
            assert_eq!(profile.shortcut_text(Action::RepeatLast), "Shift+R");
            assert!(!profile.bindings.iter().any(|binding| binding.key == "F3"));
            for mesh in [false, true] {
                let ctx = egui::Context::default();
                let modifiers = Modifiers {
                    shift: true,
                    ..Modifiers::NONE
                };
                let _ = ctx.run(
                    egui::RawInput {
                        modifiers,
                        events: vec![egui::Event::Key {
                            key: Key::R,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers,
                        }],
                        ..Default::default()
                    },
                    |ctx| {
                        assert_eq!(
                            ctx.input(|input| profile.action(input, mesh)),
                            Some(Action::RepeatLast),
                            "{}",
                            profile.name
                        );
                    },
                );
            }
        }
        let profiles = presets();
        let encoded = serde_json::to_string(&KeymapFile::new(&profiles)).unwrap();
        assert!(encoded.contains("repeat_last"));
        let decoded: KeymapFile = serde_json::from_str(&encoded).unwrap();
        decoded.validate().unwrap();
        assert_eq!(decoded.profiles, profiles);
        assert_eq!(Action::RepeatLast.registry_name(), "ui.repeat_last");
        assert_eq!(
            Action::from_registry_name("ui.repeat_last"),
            Some(Action::RepeatLast)
        );
        let entry = action_catalog()
            .iter()
            .find(|entry| entry.action == Action::RepeatLast)
            .unwrap();
        assert!(action_matches(*entry, "repeat"));
        assert!(action_matches(*entry, "last"));
    }

    #[test]
    fn keymap_exchange_round_trips_all_profiles_and_keeps_export_backup() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("with spaces/shortcuts.json");
        let mut profiles = presets();
        for profile in &mut profiles {
            assert!(conflicts(profile).is_empty(), "{}", profile.name);
            for binding in &profile.bindings {
                assert_eq!(canonical_key(&binding.key), Some(binding.key.clone()));
            }
            profile
                .bindings
                .iter_mut()
                .find(|binding| binding.action == Action::Move)
                .unwrap()
                .key = "F12".into();
        }
        export_file(&path, &profiles).unwrap();
        assert_eq!(import_file(&path).unwrap(), profiles);
        profiles[0]
            .bindings
            .iter_mut()
            .find(|binding| binding.action == Action::Move)
            .unwrap()
            .key
            .clear();
        export_file(&path, &profiles).unwrap();
        assert_eq!(import_file(&path).unwrap(), profiles);
        let backup = import_file(&path.with_extension("json.bak")).unwrap();
        assert_eq!(backup[0].shortcut_text(Action::Move), "F12");
        assert_eq!(profiles[0].shortcut_text(Action::Move), "Unbound");
    }

    #[test]
    fn keymap_import_replaces_requested_profile_without_partial_application() {
        let current = presets();
        let mut incoming = current[1].clone();
        incoming
            .bindings
            .iter_mut()
            .find(|binding| binding.action == Action::Move)
            .unwrap()
            .key = "F12".into();
        // Order does not identify a binding; action, chord and context do.
        incoming.bindings.reverse();
        let merged = merge_import(&current, &[incoming.clone()]).unwrap();
        assert_eq!(merged[1].shortcut_text(Action::Move), "F12");
        for index in [0, 2, 3] {
            assert_eq!(merged[index], current[index]);
        }
        let mut invalid = current[2].clone();
        invalid.bindings[0].ctrl = !invalid.bindings[0].ctrl;
        assert!(merge_import(&current, &[incoming, invalid]).is_err());
        assert_eq!(current, presets());
    }

    #[test]
    fn keymap_exchange_rejects_future_malformed_and_structurally_changed_files() {
        let valid = KeymapFile::new(&presets());
        let mut malformed = Vec::new();
        let mut file = valid.clone();
        file.schema_version = 2;
        malformed.push(serde_json::to_value(file).unwrap());
        let mut file = valid.clone();
        file.profiles.push(file.profiles[0].clone());
        malformed.push(serde_json::to_value(file).unwrap());
        let mut file = valid.clone();
        file.profiles[0].bindings[0].key = "F99".into();
        malformed.push(serde_json::to_value(file).unwrap());
        let mut file = valid.clone();
        file.profiles[0].bindings[0] = file.profiles[0].bindings[1].clone();
        malformed.push(serde_json::to_value(file).unwrap());
        let mut file = valid.clone();
        file.profiles[0].bindings[0].context = Some("unsupported_context".into());
        malformed.push(serde_json::to_value(file).unwrap());
        let mut file = valid.clone();
        file.profiles[0].bindings.pop();
        malformed.push(serde_json::to_value(file).unwrap());
        let mut unknown = serde_json::to_value(&valid).unwrap();
        unknown["profiles"][0]["bindings"][0]["surprise"] = true.into();
        malformed.push(unknown);
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("import.json");
        for value in malformed {
            let bytes = serde_json::to_vec(&value).unwrap();
            fs::write(&path, &bytes).unwrap();
            assert!(import_file(&path).is_err(), "{value}");
            assert_eq!(fs::read(&path).unwrap(), bytes);
        }
    }

    #[test]
    fn keymap_context_validation_accepts_global_and_mesh_and_rejects_unreachable_contexts() {
        let mut valid = KeymapFile::new(&presets());
        valid.profiles[0].bindings[0].context = Some("any".into());
        valid.validate().unwrap();

        for context in [" mesh ", "meshes", ""] {
            let mut invalid = KeymapFile::new(&presets());
            invalid.profiles[0].bindings[0].context = Some(context.into());
            let error = invalid.validate().unwrap_err();
            assert!(
                error.contains("binding context") || error.contains("unsupported"),
                "{error}"
            );
        }
    }

    #[test]
    fn expanded_contexts_round_trip_on_pointer_rows_and_resolve_without_changing_legacy_modes() {
        let contexts = [
            "object",
            "mesh",
            "mesh_component",
            "uv",
            "animation",
            "node",
            "material",
            "text_field",
            "viewport_navigation",
        ];
        for context in contexts {
            assert_eq!(
                BindingContext::parse(Some(context)).unwrap().as_str(),
                context
            );
        }
        let scope_binding = |context: &str| PointerBinding {
            trigger: PointerTrigger::WheelDown,
            action: Action::Frame,
            button: None,
            key: None,
            hold_ms: None,
            ctrl: false,
            shift: false,
            alt: false,
            context: Some(context.into()),
        };
        assert_eq!(
            pointer_conflicts(&[scope_binding("any"), scope_binding("mesh")]).len(),
            1
        );
        assert_eq!(
            pointer_conflicts(&[scope_binding("mesh"), scope_binding("mesh_component")]).len(),
            1
        );
        assert!(pointer_conflicts(&[scope_binding("uv"), scope_binding("animation")]).is_empty());
        let mut profile = presets()[0].clone();
        profile.pointer_bindings = contexts
            .iter()
            .enumerate()
            .map(|(index, context)| PointerBinding {
                trigger: PointerTrigger::WheelUp,
                action: if index % 2 == 0 {
                    Action::Frame
                } else {
                    Action::FrameAll
                },
                button: None,
                key: None,
                hold_ms: None,
                ctrl: false,
                shift: false,
                alt: index == 1,
                context: Some((*context).into()),
            })
            .collect();
        KeymapFile::new(&[profile]).validate().unwrap();

        let ctx = egui::Context::default();
        let modifiers = egui::Modifiers::default();
        let input = egui::RawInput {
            modifiers,
            events: vec![egui::Event::Key {
                key: Key::F,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers,
            }],
            ..Default::default()
        };
        let _ = ctx.run(input, |ctx| {
            let mut candidate = presets()[0].clone();
            candidate.bindings.push(Binding {
                key: "F".into(),
                action: Action::Frame,
                ctrl: false,
                shift: false,
                alt: false,
                context: Some("uv".into()),
            });
            assert_eq!(
                ctx.input(|input| candidate.action_in_context(input, BindingContext::Uv)),
                Some(Action::Frame)
            );
            assert_eq!(
                ctx.input(|input| candidate.action_in_context(input, BindingContext::Object)),
                None
            );
        });
    }

    #[test]
    fn keymap_context_validation_preserves_atomic_import_and_override_behavior() {
        let current = presets();
        let mut incoming = current[0].clone();
        incoming.bindings[0].context = Some("meshes".into());
        assert!(merge_import(&current, &[incoming]).is_err());
        assert_eq!(current, presets());

        let mut profile = current[0].clone();
        let mut override_binding = BindingOverride::from_binding(&profile.bindings[0]);
        override_binding.context = Some("mesh ".into());
        assert!(apply_overrides(&mut profile, &[override_binding]).is_err());
        assert_eq!(profile, current[0]);
    }

    #[test]
    fn pointer_bindings_round_trip_buttons_wheel_double_click_and_tool_hold() {
        let current = presets();
        let mut profile = current[1].clone();
        profile.pointer_bindings = vec![
            PointerBinding {
                trigger: PointerTrigger::Button,
                action: Action::Select,
                button: Some(MouseButton::Primary),
                key: None,
                hold_ms: None,
                ctrl: false,
                shift: false,
                alt: false,
                context: None,
            },
            PointerBinding {
                trigger: PointerTrigger::WheelUp,
                action: Action::Frame,
                button: None,
                key: None,
                hold_ms: None,
                ctrl: true,
                shift: false,
                alt: false,
                context: Some("mesh".into()),
            },
            PointerBinding {
                trigger: PointerTrigger::DoubleClick,
                action: Action::SelectLoop,
                button: Some(MouseButton::Middle),
                key: None,
                hold_ms: None,
                ctrl: false,
                shift: true,
                alt: false,
                context: Some("mesh".into()),
            },
            PointerBinding {
                trigger: PointerTrigger::ToolHold,
                action: Action::Bevel,
                button: None,
                key: Some("B".into()),
                hold_ms: Some(250),
                ctrl: false,
                shift: false,
                alt: true,
                context: Some("mesh".into()),
            },
        ];
        let file = KeymapFile::new(&[profile.clone()]);
        file.validate().unwrap();
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("pointer-bindings.json");
        export_file(&path, &[profile.clone()]).unwrap();
        let imported = import_file(&path).unwrap();
        assert_eq!(imported[0].pointer_bindings, profile.pointer_bindings);
    }

    #[test]
    fn pointer_binding_validation_rejects_ambiguous_or_malformed_gestures_atomically() {
        let current = presets();
        let mut profile = current[0].clone();
        let valid = PointerBinding {
            trigger: PointerTrigger::Button,
            action: Action::Select,
            button: Some(MouseButton::Primary),
            key: None,
            hold_ms: None,
            ctrl: false,
            shift: false,
            alt: false,
            context: None,
        };
        profile.pointer_bindings = vec![valid.clone(), valid.clone()];
        assert!(merge_import(&current, &[profile.clone()]).is_err());
        assert_eq!(current, presets());

        for malformed in [
            PointerBinding {
                key: Some("B".into()),
                ..valid.clone()
            },
            PointerBinding {
                trigger: PointerTrigger::WheelDown,
                button: Some(MouseButton::Middle),
                ..valid.clone()
            },
            PointerBinding {
                trigger: PointerTrigger::ToolHold,
                button: Some(MouseButton::Primary),
                hold_ms: Some(10),
                ..valid.clone()
            },
            PointerBinding {
                trigger: PointerTrigger::ToolHold,
                button: None,
                key: None,
                hold_ms: Some(250),
                ..valid.clone()
            },
        ] {
            let mut candidate = current[0].clone();
            candidate.pointer_bindings = vec![malformed];
            assert!(merge_import(&current, &[candidate]).is_err());
        }
        assert_eq!(current, presets());
    }

    #[test]
    fn mouse_navigation_override_round_trips_without_changing_keyboard_bindings() {
        let current = presets();
        let mut incoming = current[1].clone();
        let original_bindings = incoming.bindings.clone();
        let custom = MouseNavigationConfig {
            orbit: MouseGesture::new(MouseButton::Secondary, false, false, false),
            pan: MouseGesture::new(MouseButton::Primary, true, false, false),
            invert_wheel: true,
        };
        incoming.mouse_navigation_config = Some(custom.clone());
        let merged = merge_import(&current, &[incoming]).unwrap();
        assert_eq!(merged[1].bindings, original_bindings);
        assert_eq!(merged[1].resolved_mouse_navigation(), custom);

        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("mouse-navigation.json");
        export_file(&path, &[merged[1].clone()]).unwrap();
        let imported = import_file(&path).unwrap();
        assert_eq!(imported[0].resolved_mouse_navigation(), custom);
        assert_eq!(imported[0].bindings, original_bindings);
    }

    #[test]
    fn mouse_navigation_rejects_colliding_gestures_atomically() {
        let current = presets();
        let mut incoming = current[0].clone();
        incoming.mouse_navigation_config = Some(MouseNavigationConfig::new(
            MouseGesture::new(MouseButton::Middle, false, false, false),
            MouseGesture::new(MouseButton::Middle, false, false, false),
        ));
        assert!(merge_import(&current, &[incoming]).is_err());
        assert_eq!(current, presets());
    }

    #[test]
    fn global_shortcuts_cannot_shadow_component_shortcuts() {
        let mut profile = presets().remove(0);
        let mut select = profile.bindings[0].clone();
        select.context = None;
        let mut component = select.clone();
        component.context = Some("mesh".into());
        component.action = Action::Extrude;
        profile.bindings = vec![select, component];
        assert_eq!(
            conflicts(&profile),
            vec![BindingConflict {
                first: 0,
                second: 1
            }]
        );
        profile.bindings[0].key.clear();
        assert!(conflicts(&profile).is_empty());
    }

    #[test]
    fn lasso_shortcut_is_reachable_only_in_component_mode_in_every_profile() {
        for profile in presets() {
            for mesh in [false, true] {
                let ctx = eframe::egui::Context::default();
                let modifiers = eframe::egui::Modifiers {
                    shift: true,
                    ..Default::default()
                };
                let input = eframe::egui::RawInput {
                    modifiers,
                    events: vec![eframe::egui::Event::Key {
                        key: Key::B,
                        physical_key: None,
                        pressed: true,
                        repeat: false,
                        modifiers,
                    }],
                    ..Default::default()
                };
                let _ = ctx.run(input, |ctx| {
                    assert_eq!(
                        ctx.input(|i| profile.action(i, mesh)),
                        mesh.then_some(Action::LassoSelect),
                        "{}",
                        profile.name
                    );
                });
                assert_eq!(profile.shortcut_text(Action::LassoSelect), "Shift+B [mesh]");
            }
        }
    }

    #[test]
    fn crossing_and_shortest_path_shortcuts_resolve_only_in_mesh_context() {
        for profile in presets() {
            for (key, expected) in [
                (Key::X, Action::CrossingSelection),
                (Key::P, Action::ShortestPath),
            ] {
                for mesh in [false, true] {
                    let ctx = egui::Context::default();
                    let modifiers = Modifiers {
                        shift: true,
                        ..Default::default()
                    };
                    let _ = ctx.run(
                        egui::RawInput {
                            modifiers,
                            events: vec![egui::Event::Key {
                                key,
                                physical_key: None,
                                pressed: true,
                                repeat: false,
                                modifiers,
                            }],
                            ..Default::default()
                        },
                        |ctx| {
                            assert_eq!(
                                ctx.input(|input| profile.action(input, mesh)),
                                mesh.then_some(expected),
                                "{}",
                                profile.name
                            );
                        },
                    );
                }
            }
        }
    }

    #[test]
    fn topology_shortcuts_resolve_only_in_mesh_context_for_every_profile() {
        for profile in presets() {
            for (key, shift, expected) in [
                (Key::F, true, Action::FillHoles),
                (Key::T, false, Action::Triangulate),
            ] {
                let modifiers = eframe::egui::Modifiers {
                    ctrl: true,
                    shift,
                    ..Default::default()
                };
                for mesh in [false, true] {
                    let ctx = eframe::egui::Context::default();
                    let input = eframe::egui::RawInput {
                        modifiers,
                        events: vec![eframe::egui::Event::Key {
                            key,
                            physical_key: None,
                            pressed: true,
                            repeat: false,
                            modifiers,
                        }],
                        ..Default::default()
                    };
                    let _ = ctx.run(input, |ctx| {
                        assert_eq!(
                            ctx.input(|i| profile.action(i, mesh)),
                            mesh.then_some(expected),
                            "{}",
                            profile.name
                        );
                    });
                }
            }
        }
    }
    #[test]
    fn keymap_presets_have_reachable_unique_shortcuts() {
        for profile in presets() {
            assert_eq!(profile.version, 1);
            assert!(!profile.mouse_navigation.is_empty());
            assert_eq!(profile.selection_semantics, "contextual_component_mode");
            assert_eq!(profile.tool_activation, "shortcut_or_search");
            assert_eq!(profile.conflict_policy, "reject_and_explain");
            let mut keys = std::collections::BTreeSet::new();
            for b in &profile.bindings {
                assert!(
                    Key::from_name(&b.key).is_some(),
                    "{}: {}",
                    profile.name,
                    b.key
                );
                assert!(keys.insert((&b.key, b.ctrl, b.shift, b.alt, &b.context)));
            }
            assert!(profile.bindings.iter().any(|b| b.action == Action::Move));
        }
    }

    #[test]
    fn blender_chords_follow_key_down_modifiers_even_if_the_frame_ends_differently() {
        let blender = presets().into_iter().find(|p| p.name == "Blender").unwrap();
        let ctrl = Modifiers {
            command: true,
            ..Modifiers::CTRL
        }; // Windows Ctrl
        let key_event = |pressed, modifiers| egui::Event::Key {
            key: Key::B,
            physical_key: None,
            pressed,
            repeat: false,
            modifiers,
        };
        for (pressed_with, frame_end, expected) in [
            (ctrl, Modifiers::NONE, Action::Bevel),
            (Modifiers::NONE, ctrl, Action::BoxSelect),
            (ctrl | Modifiers::SHIFT, ctrl, Action::Bridge),
        ] {
            let _ = egui::Context::default().run(
                egui::RawInput {
                    modifiers: frame_end,
                    events: vec![key_event(true, pressed_with), key_event(false, frame_end)],
                    ..Default::default()
                },
                |ctx| {
                    assert_eq!(ctx.input(|i| blender.action(i, false)), None);
                    assert_eq!(
                        ctx.input(|i| blender.action_in_context(i, BindingContext::MeshComponent)),
                        Some(expected)
                    );
                    assert!(ctx.input_mut(|i| i.consume_key(pressed_with, Key::B)));
                    assert_eq!(ctx.input(|i| blender.action(i, true)), None);
                },
            );
        }
        let _ = egui::Context::default().run(
            egui::RawInput {
                modifiers: ctrl,
                events: vec![
                    key_event(false, ctrl),
                    key_event(true, ctrl | Modifiers::ALT),
                    key_event(true, Modifiers::SHIFT),
                ],
                ..Default::default()
            },
            |ctx| {
                // Ignore releases and unbound Ctrl+Alt+B; still resolve the later Shift+B.
                assert_eq!(
                    ctx.input(|i| blender.action(i, true)),
                    Some(Action::LassoSelect)
                );
            },
        );
    }

    #[test]
    fn hotkeys_resolve_by_profile_context_and_modifiers() {
        for (name, key, ctrl, mesh, expected) in [
            ("3ds Max", Key::E, false, false, Some(Action::Rotate)),
            ("Blender", Key::E, false, true, Some(Action::Extrude)),
            ("Blender", Key::E, false, false, None),
            ("Maya", Key::E, true, true, Some(Action::Extrude)),
            ("Maya", Key::E, false, true, Some(Action::Rotate)),
            ("Blender", Key::Num2, false, true, Some(Action::EdgeMode)),
            ("Blender", Key::Num2, false, false, None),
            ("3ds Max", Key::Num2, false, false, Some(Action::EdgeMode)),
            ("Maya", Key::F10, false, false, Some(Action::EdgeMode)),
            ("3ds Max", Key::Num1, false, false, Some(Action::VertexMode)),
            ("Blender", Key::Num1, false, true, Some(Action::VertexMode)),
            ("Blender", Key::Num1, false, false, None),
            ("Maya", Key::F9, false, false, Some(Action::VertexMode)),
            ("3ds Max", Key::Delete, false, true, Some(Action::Delete)),
            ("Blender", Key::Delete, false, true, Some(Action::Delete)),
            ("Maya", Key::Delete, false, true, Some(Action::Delete)),
            ("Blender", Key::R, true, true, Some(Action::LoopCut)),
            ("Blender", Key::R, true, false, None),
            ("3ds Max", Key::R, true, true, Some(Action::LoopCut)),
            ("Maya", Key::R, true, true, Some(Action::LoopCut)),
            ("3ds Max", Key::Home, false, false, Some(Action::FrameAll)),
            ("Blender", Key::Home, false, false, Some(Action::FrameAll)),
            ("Maya", Key::Home, false, false, Some(Action::FrameAll)),
            (
                "3ds Max",
                Key::Num5,
                false,
                false,
                Some(Action::ToggleProjection),
            ),
            (
                "Blender",
                Key::Num5,
                false,
                false,
                Some(Action::ToggleProjection),
            ),
            (
                "Maya",
                Key::Num5,
                false,
                false,
                Some(Action::ToggleProjection),
            ),
        ] {
            let profile = presets().into_iter().find(|p| p.name == name).unwrap();
            let ctx = eframe::egui::Context::default();
            let modifiers = eframe::egui::Modifiers {
                ctrl,
                ..Default::default()
            };
            let input = eframe::egui::RawInput {
                modifiers,
                events: vec![eframe::egui::Event::Key {
                    key,
                    physical_key: None,
                    pressed: true,
                    repeat: false,
                    modifiers,
                }],
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                assert_eq!(ctx.input(|i| profile.action(i, mesh)), expected)
            });
        }
    }

    #[test]
    fn action_catalog_covers_all_bindings_and_search_is_case_insensitive() {
        let catalog = action_catalog();
        for profile in presets() {
            for binding in profile.bindings {
                assert!(catalog.iter().any(|entry| entry.action == binding.action));
            }
        }
        assert!(action_matches(
            ActionEntry {
                action: Action::LoopCut,
                label: "Insert loop",
                description: "Cut a quad strip",
            },
            "QUAD"
        ));
        assert!(!action_matches(
            ActionEntry {
                action: Action::LoopCut,
                label: "Insert loop",
                description: "Cut a quad strip",
            },
            "material"
        ));
        let blender = presets()
            .into_iter()
            .find(|profile| profile.name == "Blender")
            .unwrap();
        assert_eq!(blender.shortcut_text(Action::LoopCut), "Ctrl+R [mesh]");
        assert_eq!(blender.shortcut_text(Action::FrameAll), "Home");
    }

    #[test]
    fn registry_names_round_trip_for_every_native_action() {
        let slide = action_catalog()
            .iter()
            .find(|entry| entry.action == Action::EdgeSlide)
            .unwrap();
        assert!(action_matches(*slide, "slide"));
        assert_eq!(slide.label, "Slide selected edges");
        assert_eq!(Action::EdgeSlide.registry_name(), "ui.edge_slide");
        let dissolve = action_catalog()
            .iter()
            .find(|entry| entry.action == Action::Dissolve)
            .unwrap();
        assert!(action_matches(*dissolve, "dissolve"));
        assert_eq!(Action::Dissolve.registry_name(), "ui.dissolve");
        for entry in action_catalog() {
            assert_eq!(
                Action::from_registry_name(entry.action.registry_name()),
                Some(entry.action)
            );
        }
        assert_eq!(Action::from_registry_name("ui.unknown"), None);
    }

    #[test]
    fn overrides_are_atomic_persistable_and_conflicts_are_reported() {
        let base = presets()
            .into_iter()
            .find(|profile| profile.navigation == "max")
            .unwrap();
        let mut effective = base.clone();
        let overrides = vec![BindingOverride {
            action: Action::Move,
            key: "t".into(),
            ctrl: false,
            shift: false,
            alt: false,
            context: None,
        }];
        apply_overrides(&mut effective, &overrides).unwrap();
        assert_eq!(effective.shortcut_text(Action::Move), "T");
        assert_eq!(
            overrides_against(&base, &effective),
            vec![BindingOverride {
                action: Action::Move,
                key: "T".into(),
                ctrl: false,
                shift: false,
                alt: false,
                context: None,
            }]
        );

        let before = effective.clone();
        assert!(apply_overrides(
            &mut effective,
            &[BindingOverride {
                action: Action::Move,
                key: "not-a-key".into(),
                ctrl: false,
                shift: false,
                alt: false,
                context: None,
            }]
        )
        .is_err());
        assert_eq!(effective, before);

        let mut conflicted = base.clone();
        conflicted.bindings[0].key = "W".into();
        assert_eq!(
            conflicts(&conflicted),
            vec![BindingConflict {
                first: 0,
                second: 1
            }]
        );
    }

    #[test]
    fn canonical_key_accepts_common_case_insensitive_names_and_unbound() {
        assert_eq!(canonical_key("w"), Some("W".into()));
        assert_eq!(canonical_key(" tab "), Some("Tab".into()));
        assert_eq!(canonical_key("f8"), Some("F8".into()));
        assert_eq!(canonical_key("num1"), Some("1".into()));
        assert_eq!(canonical_key(""), Some(String::new()));
        assert_eq!(canonical_key("not-a-key"), None);
    }
}
