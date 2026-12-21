//! Compact dope sheet: source tracks, exact key selection and atomic key edits.
use crate::{focus_outline, named_button, named_number, named_text, EzeeApp, ACCENT};
use eframe::egui::{self, Color32, RichText, Stroke};
use ezee_core::{
    AnimationAction, AnimationClip, AnimationShapeKeyTrack, AnimationTransformTrack, Command,
    EzeeError, Interpolation, ObjectId, PropertyKeyframe, PropertyTarget, Scene, ShapeKeyId,
    ShapeKeyKeyframe, TransformKeyframe,
};

const KEY_EPSILON: f32 = 1.0e-5;

fn keyframe_focus_rect_id() -> egui::Id {
    egui::Id::new("keyframe_editor_focus_rect")
}

/// Global modeling shortcuts yield to focused native animation controls.
pub(crate) fn keyframe_owns_keyboard_focus(ctx: &egui::Context) -> bool {
    let rect = ctx.data(|data| data.get_temp::<egui::Rect>(keyframe_focus_rect_id()));
    ctx.memory(|memory| memory.focused())
        .and_then(|id| ctx.read_response(id))
        .is_some_and(|response| {
            response.enabled() && rect.is_some_and(|rect| rect.contains(response.rect.center()))
        })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum ObjectFilter {
    #[default]
    Active,
    All,
    Object(ObjectId),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum PropertyFilter {
    #[default]
    All,
    Transform,
    ShapeKeys,
    Modifiers,
    Materials,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Property {
    Transform,
    ShapeKey(ShapeKeyId),
    Keyed(PropertyTarget),
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Track {
    object: ObjectId,
    property: Property,
}

#[derive(Clone, Debug, PartialEq)]
enum KeyValue {
    Transform(TransformKeyframe),
    Shape(ShapeKeyKeyframe),
    Property(PropertyKeyframe),
}

impl KeyValue {
    fn frame(&self) -> f32 {
        match self {
            Self::Transform(k) => k.frame,
            Self::Shape(k) => k.frame,
            Self::Property(k) => k.frame,
        }
    }
    fn frame_mut(&mut self) -> &mut f32 {
        match self {
            Self::Transform(k) => &mut k.frame,
            Self::Shape(k) => &mut k.frame,
            Self::Property(k) => &mut k.frame,
        }
    }
    fn interpolation(&self) -> Interpolation {
        match self {
            Self::Transform(k) => k.interpolation,
            Self::Shape(k) => k.interpolation,
            Self::Property(k) => k.interpolation,
        }
    }
    fn set_interpolation(&mut self, value: Interpolation) {
        match self {
            Self::Transform(k) => k.interpolation = value,
            Self::Shape(k) => k.interpolation = value,
            Self::Property(k) => k.interpolation = value,
        }
    }
}

#[derive(Clone)]
struct TrackRow {
    track: Track,
    label: String,
    keys: Vec<KeyValue>,
}

fn rows(
    scene: &Scene,
    object_filter: ObjectFilter,
    property_filter: PropertyFilter,
) -> Vec<TrackRow> {
    let mut result = Vec::new();
    for object in scene.objects().values() {
        let included = match object_filter {
            ObjectFilter::Active => scene.selection().active_object == Some(object.id),
            ObjectFilter::All => true,
            ObjectFilter::Object(id) => id == object.id,
        };
        if !included {
            continue;
        }
        if matches!(
            property_filter,
            PropertyFilter::All | PropertyFilter::Transform
        ) {
            result.push(TrackRow {
                track: Track {
                    object: object.id,
                    property: Property::Transform,
                },
                label: format!("{} / Transform", object.name),
                keys: object
                    .transform_keyframes
                    .iter()
                    .cloned()
                    .map(KeyValue::Transform)
                    .collect(),
            });
        }
        if matches!(
            property_filter,
            PropertyFilter::All | PropertyFilter::ShapeKeys
        ) {
            for shape in &object.shape_keys {
                result.push(TrackRow {
                    track: Track {
                        object: object.id,
                        property: Property::ShapeKey(shape.id),
                    },
                    label: format!("{} / {}", object.name, shape.name),
                    keys: shape
                        .keyframes
                        .iter()
                        .cloned()
                        .map(KeyValue::Shape)
                        .collect(),
                });
            }
        }
    }
    for track in scene.property_tracks() {
        let (object_id, included) = match &track.target {
            PropertyTarget::Modifier { object_id, .. } => {
                let included = matches!(
                    property_filter,
                    PropertyFilter::All | PropertyFilter::Modifiers
                ) && match object_filter {
                    ObjectFilter::Active => scene.selection().active_object == Some(*object_id),
                    ObjectFilter::All => true,
                    ObjectFilter::Object(id) => id == *object_id,
                };
                (*object_id, included)
            }
            PropertyTarget::Material { material, .. } => {
                let included = matches!(
                    property_filter,
                    PropertyFilter::All | PropertyFilter::Materials
                ) && match object_filter {
                    ObjectFilter::All => true,
                    ObjectFilter::Active | ObjectFilter::Object(_) => {
                        let id = match object_filter {
                            ObjectFilter::Object(id) => Some(id),
                            _ => scene.selection().active_object,
                        };
                        id.and_then(|id| scene.object(id).ok())
                            .is_some_and(|object| {
                                object.material.as_ref() == Some(material)
                                    || object.material_slots.contains(material)
                            })
                    }
                };
                (ObjectId(0), included)
            }
        };
        if included {
            let label = crate::property_animation::target_label(scene, &track.target);
            result.push(TrackRow {
                track: Track {
                    object: object_id,
                    property: Property::Keyed(track.target),
                },
                label,
                keys: track
                    .keyframes
                    .into_iter()
                    .map(KeyValue::Property)
                    .collect(),
            });
        }
    }
    result
}

/// Capture the active object's authored transform and shape-key tracks into a
/// reusable action.  The native panel uses this same constructor as the agent
/// command path so an action created by a human has exactly the same persisted
/// representation as one created by Python/MCP.
fn action_from_object(
    scene: &Scene,
    object_id: ObjectId,
    name: String,
) -> ezee_core::Result<AnimationAction> {
    let object = scene.object(object_id)?;
    if name.trim().is_empty() {
        return Err(EzeeError::InvalidArgument(
            "animation action name cannot be empty".into(),
        ));
    }
    let transform_tracks = if object.transform_keyframes.is_empty() {
        Vec::new()
    } else {
        vec![AnimationTransformTrack {
            object_id,
            keyframes: object.transform_keyframes.clone(),
        }]
    };
    let shape_key_tracks: Vec<AnimationShapeKeyTrack> = object
        .shape_keys
        .iter()
        .filter(|shape| !shape.keyframes.is_empty())
        .map(|shape| AnimationShapeKeyTrack {
            object_id,
            shape_key_id: shape.id,
            keyframes: shape.keyframes.clone(),
        })
        .collect();
    if transform_tracks.is_empty() && shape_key_tracks.is_empty() {
        return Err(EzeeError::InvalidArgument(
            "capture at least one transform or shape-key keyframe before creating an action".into(),
        ));
    }
    Ok(AnimationAction {
        name,
        transform_tracks,
        shape_key_tracks,
    })
}

fn read_key(scene: &Scene, track: &Track, frame: f32) -> Option<KeyValue> {
    match &track.property {
        Property::Transform => scene
            .object(track.object)
            .ok()?
            .transform_keyframes
            .iter()
            .find(|k| k.frame == frame)
            .cloned()
            .map(KeyValue::Transform),
        Property::ShapeKey(id) => scene
            .object(track.object)
            .ok()?
            .shape_keys
            .iter()
            .find(|shape| shape.id == *id)?
            .keyframes
            .iter()
            .find(|k| k.frame == frame)
            .cloned()
            .map(KeyValue::Shape),
        Property::Keyed(target) => scene
            .property_tracks()
            .into_iter()
            .find(|track| track.target == *target)?
            .keyframes
            .into_iter()
            .find(|key| key.frame == frame)
            .map(KeyValue::Property),
    }
}

/// Selection uses exact frame identity; mutation footprints follow the core
/// Set/Remove-key commands' tolerance and must be checked separately.
fn keys_near(scene: &Scene, track: &Track, frame: f32) -> Vec<KeyValue> {
    match &track.property {
        Property::Transform => scene
            .object(track.object)
            .map(|object| {
                object
                    .transform_keyframes
                    .iter()
                    .filter(|key| (key.frame - frame).abs() <= KEY_EPSILON)
                    .cloned()
                    .map(KeyValue::Transform)
                    .collect()
            })
            .unwrap_or_default(),
        Property::ShapeKey(id) => scene
            .object(track.object)
            .ok()
            .and_then(|object| object.shape_keys.iter().find(|shape| shape.id == *id))
            .map(|shape| {
                shape
                    .keyframes
                    .iter()
                    .filter(|key| (key.frame - frame).abs() <= KEY_EPSILON)
                    .cloned()
                    .map(KeyValue::Shape)
                    .collect()
            })
            .unwrap_or_default(),
        Property::Keyed(target) => scene
            .property_tracks()
            .into_iter()
            .find(|track| track.target == *target)
            .map(|track| {
                track
                    .keyframes
                    .into_iter()
                    .filter(|key| (key.frame - frame).abs() <= KEY_EPSILON)
                    .map(KeyValue::Property)
                    .collect()
            })
            .unwrap_or_default(),
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum KeyEditMode {
    #[default]
    Edit,
    Duplicate,
}

#[derive(Clone, PartialEq)]
struct KeyDraft {
    project: uuid::Uuid,
    track: Track,
    original: KeyValue,
    edited: KeyValue,
    mode: KeyEditMode,
}

impl KeyDraft {
    fn dirty(&self) -> bool {
        self.mode == KeyEditMode::Duplicate || self.original != self.edited
    }
    fn check_source(&self, scene: &Scene) -> ezee_core::Result<()> {
        if self.project != scene.project_id
            || read_key(scene, &self.track, self.original.frame()).as_ref() != Some(&self.original)
        {
            return Err(EzeeError::InvalidArgument(
                "The selected key changed or was removed; select it again before editing.".into(),
            ));
        }
        Ok(())
    }
    fn remove_command(&self) -> Command {
        match &self.track.property {
            Property::Transform => Command::RemoveTransformKeyframe {
                object_id: self.track.object,
                frame: self.original.frame(),
            },
            Property::ShapeKey(id) => Command::RemoveShapeKeyKeyframe {
                object_id: self.track.object,
                shape_key_id: *id,
                frame: self.original.frame(),
            },
            Property::Keyed(target) => Command::RemovePropertyKeyframe {
                target: target.clone(),
                frame: self.original.frame(),
            },
        }
    }
    fn check_isolated_source(&self, scene: &Scene) -> ezee_core::Result<()> {
        self.check_source(scene)?;
        if keys_near(scene, &self.track, self.original.frame())
            .iter()
            .any(|key| *key != self.original)
        {
            return Err(EzeeError::InvalidArgument(
                "An unselected key is within the source command's frame tolerance; editing or deleting this key would affect its neighbor.".into(),
            ));
        }
        Ok(())
    }
    fn delete_commands(&self, scene: &Scene) -> ezee_core::Result<Vec<Command>> {
        self.check_isolated_source(scene)?;
        Ok(vec![self.remove_command()])
    }
    fn commands(&self, scene: &Scene) -> ezee_core::Result<Vec<Command>> {
        self.check_source(scene)?;
        if !self.dirty() {
            return Ok(Vec::new());
        }
        let frame = self.edited.frame();
        if !frame.is_finite() || !(0.0..=1_000_000.0).contains(&frame) {
            return Err(EzeeError::InvalidArgument(
                "Key frame must be finite and in [0,1000000].".into(),
            ));
        }
        let moved = (frame - self.original.frame()).abs() > KEY_EPSILON;
        if self.mode == KeyEditMode::Duplicate {
            let mut expected = self.original.clone();
            *expected.frame_mut() = frame;
            if self.edited != expected {
                return Err(EzeeError::InvalidArgument(
                    "Duplicate copies the committed key's values and interpolation; cancel the duplicate to edit the source key.".into(),
                ));
            }
        } else {
            self.check_isolated_source(scene)?;
        }
        if keys_near(scene, &self.track, frame)
            .iter()
            .any(|key| self.mode == KeyEditMode::Duplicate || *key != self.original)
        {
            return Err(EzeeError::InvalidArgument(
                "Another key occupies the destination frame; choose an empty frame.".into(),
            ));
        }
        let mut commands = Vec::new();
        if moved && self.mode == KeyEditMode::Edit {
            commands.push(self.remove_command());
        }
        commands.push(match &self.edited {
            KeyValue::Transform(keyframe) => Command::SetTransformKeyframe {
                object_id: self.track.object,
                keyframe: keyframe.clone(),
            },
            KeyValue::Shape(keyframe) => {
                let Property::ShapeKey(id) = &self.track.property else {
                    unreachable!()
                };
                Command::SetShapeKeyKeyframe {
                    object_id: self.track.object,
                    shape_key_id: *id,
                    frame: keyframe.frame,
                    weight: keyframe.weight,
                    interpolation: keyframe.interpolation,
                }
            }
            KeyValue::Property(keyframe) => {
                let Property::Keyed(target) = &self.track.property else {
                    unreachable!()
                };
                Command::SetPropertyKeyframe {
                    target: target.clone(),
                    keyframe: keyframe.clone(),
                }
            }
        });
        Ok(commands)
    }
}

struct KeyPreview {
    draft: KeyDraft,
    revision: u64,
    scene: Scene,
}

/// A selected key is an exact committed snapshot, not a sampled timeline pose.
#[derive(Clone, Debug, PartialEq)]
struct KeySource {
    project: uuid::Uuid,
    track: Track,
    key: KeyValue,
}

impl KeySource {
    fn check(&self, scene: &Scene) -> ezee_core::Result<()> {
        if self.project != scene.project_id
            || read_key(scene, &self.track, self.key.frame()).as_ref() != Some(&self.key)
        {
            return Err(EzeeError::InvalidArgument(
                "A selected key changed or was removed; select the keys again before retiming."
                    .into(),
            ));
        }
        Ok(())
    }
    fn draft(&self, key: KeyValue) -> KeyDraft {
        KeyDraft {
            project: self.project,
            track: self.track.clone(),
            original: self.key.clone(),
            edited: key,
            mode: KeyEditMode::Edit,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum SelectionMode {
    #[default]
    Replace,
    Add,
    Toggle,
}

impl SelectionMode {
    fn with_modifiers(self, modifiers: egui::Modifiers) -> Self {
        if modifiers.ctrl || modifiers.command {
            Self::Toggle
        } else if modifiers.shift {
            Self::Add
        } else {
            self
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum RetimeMode {
    #[default]
    Offset,
    Scale,
}

#[derive(Clone, Debug)]
struct RetimeDraft {
    sources: Vec<KeySource>,
    mode: RetimeMode,
    offset: f64,
    pivot: f64,
    scale: f64,
}

impl PartialEq for RetimeDraft {
    fn eq(&self, other: &Self) -> bool {
        self.sources == other.sources
            && self.mode == other.mode
            && match self.mode {
                RetimeMode::Offset => self.offset == other.offset,
                RetimeMode::Scale => self.pivot == other.pivot && self.scale == other.scale,
            }
    }
}

impl RetimeDraft {
    fn destination_frame(&self, frame: f32) -> f64 {
        let frame = f64::from(frame);
        match self.mode {
            RetimeMode::Offset => frame + self.offset,
            RetimeMode::Scale => {
                // Use displacement near scale=1 to retain small source frames
                // around distant pivots. The direct form retains precision
                // near scale=0; a fused add avoids an extra cancellation.
                let displacement_scale = self.scale - 1.0;
                if displacement_scale.abs() < self.scale.abs() {
                    (frame - self.pivot).mul_add(displacement_scale, frame)
                } else {
                    (frame - self.pivot).mul_add(self.scale, self.pivot)
                }
            }
        }
    }

    /// Only moving keys initiate removal. A stationary pivot key is rewritten
    /// only if another selected key's actual removal footprint consumes it.
    fn removal_plan(&self, destinations: &[KeySource]) -> (Vec<usize>, Vec<bool>) {
        let mut removals = Vec::new();
        let mut removed = vec![false; self.sources.len()];
        for (index, (source, destination)) in self.sources.iter().zip(destinations).enumerate() {
            if removed[index] || source.key.frame() == destination.key.frame() {
                continue;
            }
            removals.push(index);
            for (other_index, other) in self.sources.iter().enumerate() {
                if other.track == source.track
                    && (other.key.frame() - source.key.frame()).abs() <= KEY_EPSILON
                {
                    removed[other_index] = true;
                }
            }
        }
        (removals, removed)
    }

    fn destinations(&self, scene: &Scene) -> ezee_core::Result<Vec<KeySource>> {
        if self.sources.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "Select committed keys before retiming.".into(),
            ));
        }
        if match self.mode {
            RetimeMode::Offset => !self.offset.is_finite() || self.offset == 0.0,
            RetimeMode::Scale => {
                !self.pivot.is_finite() || !self.scale.is_finite() || self.scale == 0.0
            }
        } {
            return Err(EzeeError::InvalidArgument(
                "Offset must be finite and nonzero; scale mode requires a finite pivot and finite, nonzero time scale.".into(),
            ));
        }
        let all_tracks = rows(scene, ObjectFilter::All, PropertyFilter::All);
        let mut destinations: Vec<KeySource> = Vec::with_capacity(self.sources.len());
        for (index, source) in self.sources.iter().enumerate() {
            source.check(scene)?;
            if self.sources[..index]
                .iter()
                .any(|other| other.track == source.track && other.key.frame() == source.key.frame())
            {
                return Err(EzeeError::InvalidArgument(
                    "A source key is selected twice.".into(),
                ));
            }
            let precise = self.destination_frame(source.key.frame());
            let frame = precise as f32;
            if !precise.is_finite() || !(0.0..=1_000_000.0).contains(&precise) || !frame.is_finite()
            {
                return Err(EzeeError::InvalidArgument(
                    "Every destination must be finite and in [0,1000000].".into(),
                ));
            }
            if precise != f64::from(source.key.frame())
                && (frame - source.key.frame()).abs() <= KEY_EPSILON
            {
                return Err(EzeeError::InvalidArgument(
                    "A moving key collapses within its source frame tolerance after f32 rounding."
                        .into(),
                ));
            }
            let mut destination = source.clone();
            *destination.key.frame_mut() = frame;
            destinations.push(destination);
        }
        if destinations.iter().all(|destination| {
            self.sources
                .iter()
                .any(|source| source.track == destination.track && source.key == destination.key)
        }) {
            return Err(EzeeError::InvalidArgument(
                "The retime is a whole-selection no-op; change the pivot, scale, or offset.".into(),
            ));
        }
        let (removals, removed) = self.removal_plan(&destinations);
        for index in removals {
            let source = &self.sources[index];
            if keys_near(scene, &source.track, source.key.frame())
                .iter()
                .any(|key| {
                    !self
                        .sources
                        .iter()
                        .any(|selected| selected.track == source.track && selected.key == *key)
                })
            {
                return Err(EzeeError::InvalidArgument(
                    "An unselected key is within a selected source's removal tolerance; include that neighbor or change the selection before retiming.".into(),
                ));
            }
        }
        for (index, destination) in destinations.iter().enumerate() {
            if destinations[..index].iter().any(|other| {
                other.track == destination.track
                    && (other.key.frame() - destination.key.frame()).abs() <= KEY_EPSILON
            }) {
                return Err(EzeeError::InvalidArgument(
                    "Selected destinations collapse onto the same frame after f32 rounding.".into(),
                ));
            }
            if !removed[index] {
                continue;
            }
            let occupied = all_tracks
                .iter()
                .find(|row| row.track == destination.track)
                .is_some_and(|row| {
                    row.keys.iter().any(|key| {
                        (key.frame() - destination.key.frame()).abs() <= KEY_EPSILON
                            && !self.sources.iter().any(|selected| {
                                selected.track == destination.track && selected.key == *key
                            })
                    })
                });
            if occupied {
                return Err(EzeeError::InvalidArgument(
                    "An unselected key occupies a destination frame; change the retime settings or selection.".into(),
                ));
            }
        }
        Ok(destinations)
    }

    fn commands(&self, scene: &Scene) -> ezee_core::Result<Vec<Command>> {
        let destinations = self.destinations(scene)?;
        // Remove every source before inserting any destination. This permits
        // moving onto a frame vacated by another selected key in the same batch.
        let mut commands = Vec::new();
        let (removals, removed) = self.removal_plan(&destinations);
        for index in removals {
            let source = &self.sources[index];
            commands.push(source.draft(source.key.clone()).remove_command());
        }
        for (index, destination) in destinations.into_iter().enumerate() {
            if !removed[index] {
                continue;
            }
            // Validation above already accounted for all simultaneous removals.
            // Generate the typed insertion without a second collision lookup.
            commands.push(set_key_command(&destination.track, &destination.key));
        }
        Ok(commands)
    }
}

fn set_key_command(track: &Track, key: &KeyValue) -> Command {
    match (&track.property, key) {
        (Property::Transform, KeyValue::Transform(keyframe)) => Command::SetTransformKeyframe {
            object_id: track.object,
            keyframe: keyframe.clone(),
        },
        (Property::ShapeKey(id), KeyValue::Shape(keyframe)) => Command::SetShapeKeyKeyframe {
            object_id: track.object,
            shape_key_id: *id,
            frame: keyframe.frame,
            weight: keyframe.weight,
            interpolation: keyframe.interpolation,
        },
        (Property::Keyed(target), KeyValue::Property(keyframe)) => Command::SetPropertyKeyframe {
            target: target.clone(),
            keyframe: keyframe.clone(),
        },
        _ => unreachable!("key snapshot must belong to its track"),
    }
}

struct RetimePreview {
    draft: RetimeDraft,
    revision: u64,
    scene: Scene,
}

#[derive(Clone)]
struct TimelineGuard {
    project: uuid::Uuid,
    revision: u64,
    frame: f32,
    settings: ezee_core::AnimationSettings,
}

impl TimelineGuard {
    fn new(scene: &Scene) -> Self {
        Self {
            project: scene.project_id,
            revision: scene.revision,
            frame: scene.current_frame,
            settings: scene.animation_settings.clone(),
        }
    }

    fn matches(&self, scene: &Scene) -> bool {
        self.project == scene.project_id
            && self.revision == scene.revision
            && self.frame == scene.current_frame
            && self.settings == scene.animation_settings
    }
}

enum TimelineGesture {
    Box {
        anchor: egui::Pos2,
        pointer: egui::Pos2,
        mode: SelectionMode,
        visible: Vec<KeySource>,
        moved: bool,
    },
    Retime {
        anchor_x: f32,
        pixels_per_frame: f64,
        moving: bool,
        click_source: Option<KeySource>,
    },
}

struct TimelineSession {
    guard: TimelineGuard,
    selection_before: Vec<KeySource>,
    viewport: egui::Rect,
    gesture: Option<TimelineGesture>,
}

struct TimelineRow {
    row: TrackRow,
    response: egui::Response,
    plot: egui::Rect,
    clip: egui::Rect,
}

struct TimelineOutput {
    scrub: Option<f32>,
    rows: Vec<TimelineRow>,
    viewport: egui::Rect,
}

#[derive(Default)]
pub struct KeyframeEditor {
    object_filter: ObjectFilter,
    property_filter: PropertyFilter,
    selected: Option<KeyDraft>,
    error: Option<String>,
    preview: Option<KeyPreview>,
    selection: Vec<KeySource>,
    selection_mode: SelectionMode,
    retime: Option<RetimeDraft>,
    retime_preview: Option<RetimePreview>,
    timeline: Option<TimelineSession>,
    /// Native controls for the persisted reusable animation library. These
    /// are intentionally lightweight authoring fields; the command remains
    /// the source of truth and can be replayed by agents.
    library_action_name: String,
    library_action_source: String,
    library_duplicate_name: String,
    library_clip_name: String,
    library_clip_action: String,
    library_clip_frame_start: f32,
    library_clip_frame_end: f32,
    library_clip_action_frame_start: f32,
    library_clip_action_frame_end: f32,
    library_clip_looped: bool,
}

impl KeyframeEditor {
    pub fn dirty(&self) -> bool {
        self.timeline.is_some()
            || self.retime.is_some()
            || self.selected.as_ref().is_some_and(KeyDraft::dirty)
    }
    pub fn pending_commands(&self, scene: &Scene) -> ezee_core::Result<Vec<Command>> {
        if self
            .timeline
            .as_ref()
            .is_some_and(|session| session.gesture.is_some())
        {
            return Err(EzeeError::InvalidArgument(
                "Release or cancel the timeline gesture before saving.".into(),
            ));
        }
        if self
            .timeline
            .as_ref()
            .is_some_and(|session| !session.guard.matches(scene))
        {
            return Err(EzeeError::InvalidArgument(
                "The timeline source changed; cancel the drag draft.".into(),
            ));
        }
        if let Some(draft) = &self.retime {
            return draft.commands(scene);
        }
        self.selected
            .as_ref()
            .map_or(Ok(Vec::new()), |draft| draft.commands(scene))
    }
    pub fn cancel(&mut self) {
        self.selected = None;
        self.error = None;
        self.preview = None;
        self.selection.clear();
        self.retime = None;
        self.retime_preview = None;
        self.timeline = None;
    }
    pub fn reconcile(&mut self, scene: &Scene) {
        if self
            .timeline
            .as_ref()
            .is_some_and(|session| !session.guard.matches(scene))
        {
            self.cancel_timeline(scene);
            self.error = Some("Timeline gesture cancelled because the scene changed.".into());
        }
        if self
            .selection
            .iter()
            .any(|source| source.check(scene).is_err())
            || self
                .selected
                .as_ref()
                .is_some_and(|draft| draft.check_source(scene).is_err())
        {
            self.cancel();
        }
        if let ObjectFilter::Object(id) = self.object_filter {
            if scene.object(id).is_err() {
                self.object_filter = ObjectFilter::Active;
            }
        }
        if self.preview_scene(scene).is_none() {
            self.preview = None;
            self.retime_preview = None;
        }
    }
    /// Candidate geometry is valid only for the exact source and current draft.
    /// The candidate scrubs to the destination without changing the saved frame.
    pub fn preview_scene(&self, scene: &Scene) -> Option<&Scene> {
        if self
            .timeline
            .as_ref()
            .is_some_and(|session| !session.guard.matches(scene))
        {
            return None;
        }
        if let Some(preview) = &self.retime_preview {
            return (preview.scene.project_id == scene.project_id
                && preview.revision == scene.revision
                && self.retime.as_ref() == Some(&preview.draft)
                && preview.draft.destinations(scene).is_ok())
            .then_some(&preview.scene);
        }
        let preview = self.preview.as_ref()?;
        (preview.scene.project_id == scene.project_id
            && preview.revision == scene.revision
            && self.selected.as_ref() == Some(&preview.draft)
            && preview.draft.check_source(scene).is_ok())
        .then_some(&preview.scene)
    }
    fn start_duplicate(&mut self, scene: &Scene, destination: f32) -> ezee_core::Result<()> {
        if self.retime.is_some() {
            return Err(EzeeError::InvalidArgument(
                "Apply or cancel the retime draft first.".into(),
            ));
        }
        let selected = self.selected.as_ref().ok_or_else(|| {
            EzeeError::InvalidArgument(
                "Select an exact animation key before duplicating it.".into(),
            )
        })?;
        selected.check_source(scene)?;
        if selected.dirty() {
            return Err(EzeeError::InvalidArgument(
                "Apply or reset the key edit before duplicating its committed values.".into(),
            ));
        }
        let mut draft = selected.clone();
        draft.mode = KeyEditMode::Duplicate;
        draft.edited = draft.original.clone();
        *draft.edited.frame_mut() = destination;
        self.selected = Some(draft);
        self.preview = None;
        self.error = None;
        Ok(())
    }
    fn preview_duplicate(&mut self, scene: &Scene) -> ezee_core::Result<()> {
        self.preview = None;
        let result: ezee_core::Result<KeyPreview> = (|| {
            let draft = self
                .selected
                .as_ref()
                .filter(|draft| draft.mode == KeyEditMode::Duplicate)
                .ok_or_else(|| {
                    EzeeError::InvalidArgument(
                        "Start a duplicate key draft before previewing it.".into(),
                    )
                })?;
            let mut commands = draft.commands(scene)?;
            // Keys can be authored outside playback. Extend only this disposable
            // candidate's range so its destination pose can still be inspected.
            let mut settings = scene.animation_settings.clone();
            let frame = draft.edited.frame();
            if frame < settings.frame_start || frame > settings.frame_end {
                settings.frame_start = settings.frame_start.min(frame);
                settings.frame_end = settings.frame_end.max(frame);
                commands.push(Command::SetAnimationSettings { settings });
            }
            commands.push(Command::SetFrame { frame });
            Ok(KeyPreview {
                draft: draft.clone(),
                revision: scene.revision,
                scene: scene.preview_commands(commands)?,
            })
        })();
        match result {
            Ok(preview) => {
                self.preview = Some(preview);
                self.error = None;
                Ok(())
            }
            Err(error) => {
                self.error = Some(error.to_string());
                Err(error)
            }
        }
    }
    fn select(&mut self, scene: &Scene, track: Track, key: KeyValue) {
        self.timeline = None;
        self.selection = vec![KeySource {
            project: scene.project_id,
            track: track.clone(),
            key: key.clone(),
        }];
        self.retime = None;
        self.retime_preview = None;
        self.selected = Some(KeyDraft {
            project: scene.project_id,
            track: track.clone(),
            original: key.clone(),
            edited: key,
            mode: KeyEditMode::Edit,
        });
        self.error = None;
        self.preview = None;
    }

    fn change_selection(
        &mut self,
        scene: &Scene,
        track: Track,
        key: KeyValue,
        mode: SelectionMode,
    ) -> ezee_core::Result<()> {
        if self.dirty() {
            return Err(EzeeError::InvalidArgument(
                "Apply or cancel the key draft before changing the selection.".into(),
            ));
        }
        let source = KeySource {
            project: scene.project_id,
            track,
            key,
        };
        source.check(scene)?;
        match mode {
            SelectionMode::Replace => self.selection = vec![source],
            SelectionMode::Add | SelectionMode::Toggle => {
                if let Some(index) = self
                    .selection
                    .iter()
                    .position(|selected| *selected == source)
                {
                    if mode == SelectionMode::Toggle {
                        self.selection.remove(index);
                    }
                } else {
                    self.selection.push(source);
                }
            }
        }
        self.selected = (self.selection.len() == 1).then(|| {
            let source = &self.selection[0];
            source.draft(source.key.clone())
        });
        self.error = None;
        self.preview = None;
        Ok(())
    }

    fn sync_selected_key(&mut self) {
        self.selected = (self.selection.len() == 1).then(|| {
            let source = &self.selection[0];
            source.draft(source.key.clone())
        });
        self.preview = None;
    }

    fn cancel_timeline(&mut self, scene: &Scene) {
        let Some(session) = self.timeline.take() else {
            return;
        };
        self.retime = None;
        self.retime_preview = None;
        self.error = None;
        self.selection = session
            .selection_before
            .into_iter()
            .filter(|source| source.check(scene).is_ok())
            .collect();
        self.sync_selected_key();
    }

    /// Call before global shortcuts/viewport drawing, including with a hidden timeline.
    pub(crate) fn guard_timeline_input(&mut self, ctx: &egui::Context, scene: &Scene) {
        if self.timeline.is_none() {
            return;
        }
        let stale = self
            .timeline
            .as_ref()
            .is_some_and(|session| !session.guard.matches(scene));
        let lost_focus = !ctx.input(|input| input.focused);
        let outside = self.timeline.as_ref().is_some_and(|session| {
            session.gesture.is_some()
                && ctx.input(|input| {
                    !input.pointer.has_pointer()
                        || input
                            .pointer
                            .interact_pos()
                            .is_none_or(|pos| !session.viewport.contains(pos))
                        || input.raw_scroll_delta != egui::Vec2::ZERO
                        || input.smooth_scroll_delta != egui::Vec2::ZERO
                })
        });
        let escape = !ctx.memory(|memory| memory.any_popup_open())
            && ctx.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape));
        if stale || lost_focus || escape || outside {
            self.cancel_timeline(scene);
            if stale {
                self.error = Some("Timeline gesture cancelled because the scene changed.".into());
            }
        }
    }

    fn timeline_pointer(
        &mut self,
        ctx: &egui::Context,
        scene: &Scene,
        rows: &[TimelineRow],
        viewport: egui::Rect,
        blocked: bool,
    ) -> Option<f32> {
        self.guard_timeline_input(ctx, scene);
        let (position, pressed, down, released, modifiers, scrolled) = ctx.input(|input| {
            (
                input.pointer.interact_pos(),
                input.pointer.button_pressed(egui::PointerButton::Primary),
                input.pointer.button_down(egui::PointerButton::Primary),
                input.pointer.button_released(egui::PointerButton::Primary),
                input.modifiers,
                input.raw_scroll_delta != egui::Vec2::ZERO
                    || input.smooth_scroll_delta != egui::Vec2::ZERO,
            )
        });
        let active = self
            .timeline
            .as_ref()
            .is_some_and(|session| session.gesture.is_some());
        if active
            && (blocked
                || scrolled
                || self.timeline.as_ref().unwrap().viewport != viewport
                || position.is_none_or(|pos| !viewport.contains(pos)))
        {
            self.cancel_timeline(scene);
            return None;
        }
        if let Some(mut session) = self.timeline.take() {
            let Some(gesture) = session.gesture.as_mut() else {
                self.timeline = Some(session);
                return None;
            };
            let position = position.unwrap();
            let mut scrub = None;
            match gesture {
                TimelineGesture::Box {
                    anchor,
                    pointer,
                    mode,
                    visible,
                    moved,
                } => {
                    *pointer = position;
                    *moved |= anchor.distance(position) >= 4.0;
                    if *moved {
                        let bounds = egui::Rect::from_two_pos(*anchor, position);
                        let hits: Vec<KeySource> = rows
                            .iter()
                            .flat_map(|row| {
                                row.row.keys.iter().filter_map(|key| {
                                    let point = egui::pos2(
                                        frame_x(
                                            key.frame(),
                                            row.plot,
                                            scene.animation_settings.frame_start,
                                            scene.animation_settings.frame_end,
                                        ),
                                        row.plot.center().y,
                                    );
                                    (row.clip.contains(point)
                                        && viewport.contains(point)
                                        && bounds.contains(point))
                                    .then(|| KeySource {
                                        project: scene.project_id,
                                        track: row.row.track.clone(),
                                        key: key.clone(),
                                    })
                                })
                            })
                            .collect();
                        self.selection = session.selection_before.clone();
                        if *mode == SelectionMode::Replace {
                            self.selection.retain(|source| !visible.contains(source));
                        }
                        for source in hits {
                            if let Some(index) =
                                self.selection.iter().position(|key| *key == source)
                            {
                                if *mode == SelectionMode::Toggle {
                                    self.selection.remove(index);
                                }
                            } else {
                                self.selection.push(source);
                            }
                        }
                        self.sync_selected_key();
                    } else if released {
                        scrub = Some(clicked_frame(
                            position.x,
                            viewport,
                            scene.animation_settings.frame_start,
                            scene.animation_settings.frame_end,
                        ));
                    }
                    if released {
                        return scrub;
                    }
                }
                TimelineGesture::Retime {
                    anchor_x,
                    pixels_per_frame,
                    moving,
                    click_source,
                } => {
                    let delta = position.x - *anchor_x;
                    if *moving || delta.abs() >= 4.0 {
                        if !*moving {
                            if let Err(error) = self.start_retime(scene, 1.0) {
                                self.error = Some(error.to_string());
                                return None;
                            }
                            *moving = true;
                        }
                        let offset = f64::from(delta) / *pixels_per_frame;
                        let changed = self.retime.as_ref().unwrap().offset != offset;
                        self.retime.as_mut().unwrap().offset = offset;
                        if changed || (self.retime_preview.is_none() && self.error.is_none()) {
                            let _ = self.preview_retime(scene);
                        }
                    }
                    if released {
                        if !*moving {
                            if let Some(source) = click_source {
                                let frame = source.key.frame();
                                let _ = self.change_selection(
                                    scene,
                                    source.track.clone(),
                                    source.key.clone(),
                                    SelectionMode::Replace,
                                );
                                return Some(frame);
                            }
                            return None;
                        }
                        session.gesture = None;
                    }
                }
            }
            // Missing release events (capture lost) never publish a gesture.
            if !down && !released {
                self.timeline = Some(session);
                self.cancel_timeline(scene);
                return None;
            }
            self.timeline = Some(session);
            ctx.request_repaint();
            return None;
        }
        if !pressed
            || blocked
            || self.dirty()
            || scrolled
            || modifiers.alt
            || !ctx.input(|input| input.focused)
            || ctx.memory(|memory| memory.any_popup_open())
        {
            return None;
        }
        let position = position?;
        if !viewport.contains(position) {
            return None;
        }
        let row = rows.iter().find(|row| {
            row.plot.contains(position)
                && row.clip.contains(position)
                && (row.response.is_pointer_button_down_on()
                    || row.response.clicked_by(egui::PointerButton::Primary))
        })?;
        row.response.request_focus();
        let selection_before = self.selection.clone();
        let mode = self.selection_mode.with_modifiers(modifiers);
        let start = scene.animation_settings.frame_start;
        let end = scene.animation_settings.frame_end;
        let gesture = if let Some(key) = marker_hit(&row.row, position, row.plot, start, end) {
            let source = KeySource {
                project: scene.project_id,
                track: row.row.track.clone(),
                key: key.clone(),
            };
            if mode != SelectionMode::Replace || !self.selection.contains(&source) {
                if let Err(error) = self.change_selection(scene, row.row.track.clone(), key, mode) {
                    self.error = Some(error.to_string());
                    return None;
                }
            }
            if !self.selection.contains(&source) {
                return None;
            }
            TimelineGesture::Retime {
                anchor_x: position.x,
                pixels_per_frame: f64::from(row.plot.width()) / f64::from(end - start),
                moving: false,
                click_source: (mode == SelectionMode::Replace).then_some(source),
            }
        } else {
            let visible = rows
                .iter()
                .flat_map(|row| {
                    row.row.keys.iter().filter_map(|key| {
                        let point = egui::pos2(
                            frame_x(key.frame(), row.plot, start, end),
                            row.plot.center().y,
                        );
                        ((start..=end).contains(&key.frame())
                            && row.clip.contains(point)
                            && viewport.contains(point))
                        .then(|| KeySource {
                            project: scene.project_id,
                            track: row.row.track.clone(),
                            key: key.clone(),
                        })
                    })
                })
                .collect();
            TimelineGesture::Box {
                anchor: position,
                pointer: position,
                mode,
                visible,
                moved: false,
            }
        };
        self.timeline = Some(TimelineSession {
            guard: TimelineGuard::new(scene),
            selection_before,
            viewport,
            gesture: Some(gesture),
        });
        ctx.request_repaint();
        if released {
            return self.timeline_pointer(ctx, scene, rows, viewport, blocked);
        }
        None
    }

    fn start_retime(&mut self, scene: &Scene, offset: f64) -> ezee_core::Result<()> {
        if self.dirty() || self.selection.is_empty() {
            return Err(EzeeError::InvalidArgument(
                "Select committed keys and apply or reset existing edits before retiming.".into(),
            ));
        }
        for source in &self.selection {
            source.check(scene)?;
        }
        self.retime = Some(RetimeDraft {
            sources: self.selection.clone(),
            mode: RetimeMode::Offset,
            offset,
            pivot: f64::from(scene.current_frame),
            scale: 2.0,
        });
        self.preview = None;
        self.retime_preview = None;
        self.error = None;
        Ok(())
    }

    fn start_scale(&mut self, scene: &Scene, pivot: f64, scale: f64) -> ezee_core::Result<()> {
        self.start_retime(scene, 1.0)?;
        let draft = self.retime.as_mut().unwrap();
        draft.mode = RetimeMode::Scale;
        draft.pivot = pivot;
        draft.scale = scale;
        Ok(())
    }

    fn preview_retime(&mut self, scene: &Scene) -> ezee_core::Result<()> {
        self.retime_preview = None;
        let result: ezee_core::Result<RetimePreview> = (|| {
            if self
                .timeline
                .as_ref()
                .is_some_and(|session| !session.guard.matches(scene))
            {
                return Err(EzeeError::InvalidArgument(
                    "The timeline source changed; cancel the drag draft.".into(),
                ));
            }
            let draft = self.retime.as_ref().ok_or_else(|| {
                EzeeError::InvalidArgument("Start a retime draft before previewing.".into())
            })?;
            let destinations = draft.destinations(scene)?;
            let mut commands = draft.commands(scene)?;
            let frame = destinations[0].key.frame();
            let mut settings = scene.animation_settings.clone();
            for destination in &destinations {
                settings.frame_start = settings.frame_start.min(destination.key.frame());
                settings.frame_end = settings.frame_end.max(destination.key.frame());
            }
            if settings != scene.animation_settings {
                commands.push(Command::SetAnimationSettings { settings });
            }
            commands.push(Command::SetFrame { frame });
            Ok(RetimePreview {
                draft: draft.clone(),
                revision: scene.revision,
                scene: scene.preview_commands(commands)?,
            })
        })();
        match result {
            Ok(preview) => {
                self.retime_preview = Some(preview);
                self.error = None;
                Ok(())
            }
            Err(error) => {
                self.error = Some(error.to_string());
                Err(error)
            }
        }
    }
}

// Row identity is part of the hit test, so keys on different properties never
// steal a click. Only actual in-range markers participate; subframes stay exact.
fn marker_hit(
    row: &TrackRow,
    pointer: egui::Pos2,
    plot: egui::Rect,
    start: f32,
    end: f32,
) -> Option<KeyValue> {
    if !plot.contains(pointer) {
        return None;
    }
    row.keys
        .iter()
        .filter(|key| (start..=end).contains(&key.frame()))
        .map(|key| {
            (
                key,
                (frame_x(key.frame(), plot, start, end) - pointer.x).abs(),
            )
        })
        .filter(|(_, distance)| *distance <= 8.0)
        .min_by(|(_, a), (_, b)| a.total_cmp(b))
        .map(|(key, _)| key.clone())
}

fn frame_x(frame: f32, plot: egui::Rect, start: f32, end: f32) -> f32 {
    plot.left() + (frame - start) / (end - start) * plot.width()
}

fn clicked_frame(x: f32, plot: egui::Rect, start: f32, end: f32) -> f32 {
    (start + ((x - plot.left()) / plot.width().max(1.0)).clamp(0.0, 1.0) * (end - start))
        .round()
        .clamp(start, end)
}

fn timeline_tracks(
    ui: &mut egui::Ui,
    scene: &Scene,
    editor: &mut KeyframeEditor,
    tracks: &[TrackRow],
    blocked: bool,
) -> TimelineOutput {
    let start = scene.animation_settings.frame_start;
    let end = scene.animation_settings.frame_end;
    let mut timeline_rows = Vec::new();
    let output = egui::ScrollArea::vertical()
            .id_salt("keyframe_tracks")
            .drag_to_scroll(false)
            .max_height(110.0)
            .show(ui, |ui| {
                if tracks.is_empty() {
                    ui.weak(
                        "No tracks match these filters. Select an object or choose All objects.",
                    );
                }
                for row in tracks {
                    ui.push_id(
                        (row.track.object.0, format!("{:?}", row.track.property)),
                        |ui| {
                            ui.horizontal(|ui| {
                                ui.add_sized(
                                    [170.0, 21.0],
                                    egui::Label::new(&row.label).truncate(),
                                )
                                .on_hover_text(&row.label);
                                let (response, painter) = ui.allocate_painter(
                                    egui::vec2(ui.available_width().max(40.0), 23.0),
                                    egui::Sense::click_and_drag(),
                                );
                                let plot = response.rect.shrink2(egui::vec2(6.0, 0.0));
                                response.widget_info(|| egui::WidgetInfo::labeled(
                                    egui::WidgetType::Other, !blocked,
                                    format!("Animation key track {}", row.label),
                                ));
                                painter.rect_filled(response.rect, 2.0, Color32::from_gray(25));
                                for i in 0..=4 {
                                    let frame = start + (end - start) * i as f32 / 4.0;
                                    let x = frame_x(frame, plot, start, end);
                                    painter.line_segment(
                                        [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
                                        Stroke::new(1.0, Color32::from_gray(48)),
                                    );
                                }
                                if (start..=end).contains(&scene.current_frame) {
                                    let x = frame_x(scene.current_frame, plot, start, end);
                                    painter.line_segment(
                                        [egui::pos2(x, plot.top()), egui::pos2(x, plot.bottom())],
                                        Stroke::new(1.5, ACCENT),
                                    );
                                }
                                for key in row
                                    .keys
                                    .iter()
                                    .filter(|k| (start..=end).contains(&k.frame()))
                                {
                                    let x = frame_x(key.frame(), plot, start, end);
                                    let color = match &row.track.property {
                                        Property::Transform => Color32::from_rgb(236, 177, 74),
                                        Property::ShapeKey(_) => Color32::from_rgb(126, 165, 239),
                                        Property::Keyed(PropertyTarget::Modifier { .. }) => ACCENT,
                                        Property::Keyed(PropertyTarget::Material { .. }) => {
                                            Color32::from_rgb(235, 145, 202)
                                        }
                                    };
                                    let selected =
                                        editor.selection.iter().any(|source| {
                                            source.track == row.track && source.key == *key
                                        });
                                    painter.circle_filled(
                                        egui::pos2(x, plot.center().y),
                                        if selected { 5.5 } else { 4.0 },
                                        color,
                                    );
                                    painter.text(
                                        egui::pos2(x + 6.0, plot.center().y),
                                        egui::Align2::LEFT_CENTER,
                                        if key.interpolation() == Interpolation::Linear {
                                            "L"
                                        } else {
                                            "S"
                                        },
                                        egui::FontId::monospace(9.0),
                                        color,
                                    );
                                }
                                if row.keys.is_empty() {
                                    painter.text(
                                        plot.center(),
                                        egui::Align2::CENTER_CENTER,
                                        "No keys",
                                        egui::FontId::proportional(10.0),
                                        Color32::GRAY,
                                    );
                                }
                                if let Some(draft) =
                                    editor.selected.as_ref().filter(|draft| {
                                        draft.mode == KeyEditMode::Duplicate
                                            && draft.track == row.track
                                    })
                                {
                                    let frame = draft.edited.frame();
                                    if frame.is_finite() && (start..=end).contains(&frame) {
                                        let point = egui::pos2(
                                            frame_x(frame, plot, start, end),
                                            plot.center().y,
                                        );
                                        painter.circle_stroke(
                                            point,
                                            7.0,
                                            Stroke::new(2.0, Color32::from_rgb(110, 225, 210)),
                                        );
                                        painter.text(
                                            point + egui::vec2(8.0, -7.0),
                                            egui::Align2::LEFT_BOTTOM,
                                            "Copy draft",
                                            egui::FontId::monospace(9.0),
                                            Color32::from_rgb(110, 225, 210),
                                        );
                                    }
                                }
                                if let Some(draft) = &editor.retime {
                                    for source in draft
                                        .sources
                                        .iter()
                                        .filter(|source| source.track == row.track)
                                    {
                                        let frame =
                                            draft.destination_frame(source.key.frame()) as f32;
                                        if frame.is_finite() && (start..=end).contains(&frame) {
                                            let point = egui::pos2(
                                                frame_x(frame, plot, start, end),
                                                plot.center().y,
                                            );
                                            painter.circle_stroke(
                                                point,
                                                7.0,
                                                Stroke::new(2.0, Color32::from_rgb(110, 225, 210)),
                                            );
                                            painter.text(
                                                point + egui::vec2(8.0, -7.0),
                                                egui::Align2::LEFT_BOTTOM,
                                                "Retime draft",
                                                egui::FontId::monospace(9.0),
                                                Color32::from_rgb(110, 225, 210),
                                            );
                                        }
                                    }
                                }
                                // A release is still drawn with its gesture snapshot.
                                // Opening a tooltip here leaves previous-frame tooltip
                                // hit rectangles over the next immediate marker press.
                                if let Some(pos) = response.hover_pos().filter(|_| editor.timeline.is_none()
                                    && !ui.input(|input| input.pointer.any_down())) {
                                    let tooltip = marker_hit(row, pos, plot, start, end)
                                        .map_or_else(
                                            || {
                                                format!(
                                                    "Frame {:.0} · Click to scrub; drag to box-select visible keys",
                                                    clicked_frame(pos.x, plot, start, end)
                                                )
                                            },
                                            |k| {
                                                format!(
                                                    "Frame {} · {:?} · Click to edit; drag to preview retiming",
                                                    k.frame(),
                                                    k.interpolation()
                                                )
                                            },
                                        );
                                    response.clone().on_hover_text(tooltip);
                                }
                                timeline_rows.push(TimelineRow {
                                    row: row.clone(), response, plot, clip: ui.clip_rect(),
                                });
                            });
                        },
                    );
                }
            });
    let viewport = timeline_rows.first().map_or(egui::Rect::NOTHING, |row| {
        egui::Rect::from_min_max(
            egui::pos2(row.plot.left(), output.inner_rect.top()),
            egui::pos2(row.plot.right(), output.inner_rect.bottom()),
        )
        .intersect(ui.clip_rect())
    });
    let scrub = editor.timeline_pointer(ui.ctx(), scene, &timeline_rows, viewport, blocked);
    if let Some(TimelineSession {
        gesture: Some(TimelineGesture::Box {
            anchor, pointer, ..
        }),
        ..
    }) = &editor.timeline
    {
        ui.painter().with_clip_rect(viewport).rect_filled(
            egui::Rect::from_two_pos(*anchor, *pointer),
            0.0,
            Color32::from_rgba_unmultiplied(90, 180, 210, 45),
        );
        ui.painter().with_clip_rect(viewport).rect_stroke(
            egui::Rect::from_two_pos(*anchor, *pointer),
            0.0,
            Stroke::new(1.0, ACCENT),
            egui::StrokeKind::Inside,
        );
    }
    TimelineOutput {
        scrub,
        rows: timeline_rows,
        viewport,
    }
}

// The smoke workflow and regressions use the actual timeline widgets and pointer path.
fn timeline_pointer_frame(
    ctx: &egui::Context,
    scene: &Scene,
    editor: &mut KeyframeEditor,
    events: Vec<egui::Event>,
    modifiers: egui::Modifiers,
    focused: bool,
) -> TimelineOutput {
    let mut output = None;
    let _ = ctx.run(
        egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(1000.0, 300.0),
            )),
            events,
            modifiers,
            focused,
            ..Default::default()
        },
        |ctx| {
            editor.guard_timeline_input(ctx, scene);
            egui::CentralPanel::default().show(ctx, |ui| {
                let tracks = rows(scene, editor.object_filter, editor.property_filter);
                output = Some(timeline_tracks(ui, scene, editor, &tracks, false));
                ctx.data_mut(|data| data.insert_temp(keyframe_focus_rect_id(), ui.max_rect()));
            });
        },
    );
    output.unwrap()
}

fn timeline_pointer_events(
    position: egui::Pos2,
    pressed: Option<bool>,
    modifiers: egui::Modifiers,
) -> Vec<egui::Event> {
    let mut events = vec![egui::Event::PointerMoved(position)];
    if let Some(pressed) = pressed {
        events.push(egui::Event::PointerButton {
            pos: position,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        });
    }
    events
}

fn timeline_pointer_fixture() -> ezee_core::Result<Scene> {
    let mut scene = Scene::default();
    scene.execute(Command::CreateCube {
        name: "Timeline drag".into(),
        size: 2.0,
    })?;
    scene.execute(Command::SetAnimationSettings {
        settings: ezee_core::AnimationSettings {
            frame_start: 0.0,
            frame_end: 40.0,
            frame_rate: 24.0,
        },
    })?;
    for (frame, x) in [(10.0, 1.0), (20.0, 3.0)] {
        scene.execute(Command::SetTransformKeyframe {
            object_id: ObjectId(1),
            keyframe: TransformKeyframe {
                frame,
                transform: ezee_core::Transform {
                    translation: [x, 0.0, 0.0],
                    ..Default::default()
                },
                interpolation: if frame == 10.0 {
                    Interpolation::Linear
                } else {
                    Interpolation::Step
                },
            },
        })?;
    }
    scene.execute(Command::AddShapeKey {
        object_id: ObjectId(1),
        name: "Drag weight".into(),
    })?;
    let shape_key_id = scene.object(ObjectId(1))?.shape_keys[0].id;
    scene.execute(Command::SetShapeKeyKeyframe {
        object_id: ObjectId(1),
        shape_key_id,
        frame: 12.5,
        weight: 0.75,
        interpolation: Interpolation::Linear,
    })?;
    scene.execute(Command::CreateMaterial {
        material: ezee_core::Material {
            name: "Drag paint".into(),
            ..Default::default()
        },
    })?;
    scene.execute(Command::SetPropertyKeyframe {
        target: PropertyTarget::Material {
            material: "Drag paint".into(),
            property: ezee_core::MaterialProperty::Roughness,
        },
        keyframe: PropertyKeyframe {
            frame: 15.0,
            value: ezee_core::PropertyValue::Scalar(0.42),
            interpolation: Interpolation::Step,
        },
    })?;
    scene.execute(Command::SetFrame { frame: 20.0 })?;
    Ok(scene)
}

fn interpolation_ui(ui: &mut egui::Ui, key: &mut KeyValue) {
    let mut interpolation = key.interpolation();
    let combo = egui::ComboBox::new("key_interpolation", "Key interpolation")
        .selected_text(match interpolation {
            Interpolation::Linear => "Linear",
            Interpolation::Step => "Step",
        })
        .show_ui(ui, |ui| {
            focus_outline(ui.selectable_value(&mut interpolation, Interpolation::Linear, "Linear"));
            focus_outline(ui.selectable_value(&mut interpolation, Interpolation::Step, "Step"));
        });
    focus_outline(combo.response);
    key.set_interpolation(interpolation);
}

fn key_frame_control(ui: &mut egui::Ui, frame: &mut f32) -> egui::Response {
    let label = ui.label("Frame");
    named_number(
        ui.add(
            egui::DragValue::new(frame)
                .speed(0.25)
                .range(0.0..=1_000_000.0),
        )
        .labelled_by(label.id),
        "Keyframe number",
        f64::from(*frame),
    )
}

#[derive(Default)]
struct DuplicateActions {
    preview: bool,
    apply: bool,
    cancel: bool,
}

fn duplicate_controls(ui: &mut egui::Ui, draft: &mut KeyDraft) -> DuplicateActions {
    ui.small(format!(
        "Duplicate committed key {}. Values and {:?} interpolation stay unchanged; the original remains in place.",
        draft.original.frame(), draft.original.interpolation()
    ));
    let mut actions = DuplicateActions::default();
    ui.horizontal_wrapped(|ui| {
        let label = ui.label("Destination frame");
        // Keep invalid typed input visible so validation can reject it without
        // clamping a duplicate onto another authored frame.
        named_number(
            ui.add(egui::DragValue::new(draft.edited.frame_mut()).speed(0.25))
                .labelled_by(label.id),
            "Duplicate key destination frame",
            f64::from(draft.edited.frame()),
        );
        actions.preview =
            named_button(ui.button("Preview duplicate"), "Preview duplicate keyframe").clicked();
        actions.apply =
            named_button(ui.button("Apply duplicate"), "Apply duplicate keyframe").clicked();
        actions.cancel =
            named_button(ui.button("Cancel duplicate"), "Cancel duplicate keyframe").clicked();
    });
    ui.small("Choose an empty frame from 0 to 1000000, including subframes. Preview scrubs a temporary scene to the destination; Apply or Save adds one key and one undo step. Cancel discards the draft.");
    actions
}

fn retime_controls(ui: &mut egui::Ui, draft: &mut RetimeDraft) -> DuplicateActions {
    ui.small(format!(
        "Retime {} committed keys. Values and interpolation stay unchanged.",
        draft.sources.len()
    ));
    let mut actions = DuplicateActions::default();
    ui.horizontal_wrapped(|ui| {
        ui.label("Retime mode");
        for (mode, label, accessible) in [
            (RetimeMode::Offset, "Offset", "Retime mode Offset"),
            (
                RetimeMode::Scale,
                "Scale around pivot",
                "Retime mode Scale around pivot",
            ),
        ] {
            named_button(
                ui.selectable_value(&mut draft.mode, mode, label),
                accessible,
            );
        }
    });
    ui.horizontal_wrapped(|ui| {
        match draft.mode {
            RetimeMode::Offset => {
                let label = ui.label("Frame offset");
                named_number(
                    ui.add(egui::DragValue::new(&mut draft.offset).speed(0.25))
                        .labelled_by(label.id),
                    "Selected keys frame offset",
                    draft.offset,
                );
            }
            RetimeMode::Scale => {
                let label = ui.label("Pivot frame");
                named_number(
                    ui.add(egui::DragValue::new(&mut draft.pivot).speed(0.25))
                        .labelled_by(label.id),
                    "Selected keys time scale pivot",
                    draft.pivot,
                );
                let label = ui.label("Time scale");
                named_number(
                    ui.add(egui::DragValue::new(&mut draft.scale).speed(0.01))
                        .labelled_by(label.id),
                    "Selected keys time scale factor",
                    draft.scale,
                );
            }
        }
        actions.preview =
            named_button(ui.button("Preview retime"), "Preview selected key retime").clicked();
        actions.apply =
            named_button(ui.button("Apply retime"), "Apply selected key retime").clicked();
        actions.cancel =
            named_button(ui.button("Cancel retime"), "Cancel selected key retime").clicked();
    });
    ui.small("Apply or Save retimes selected keys in one undo step. Negative scale reverses time around the pivot; pivot keys stay in place. Unselected keys are preserved. Preview samples the first selected destination in a temporary scene; Cancel discards the draft.");
    actions
}

fn selection_controls(
    ui: &mut egui::Ui,
    editor: &mut KeyframeEditor,
    tracks: &[TrackRow],
) -> Option<(Track, KeyValue, SelectionMode)> {
    let mut selected = None;
    ui.horizontal_wrapped(|ui| {
        ui.label(format!("{} selected keys", editor.selection.len()));
        let combo = egui::ComboBox::new("key_selection_mode", "Key selection mode")
            .selected_text(match editor.selection_mode {
                SelectionMode::Replace => "Replace",
                SelectionMode::Add => "Add",
                SelectionMode::Toggle => "Toggle",
            })
            .width(75.0)
            .show_ui(ui, |ui| {
                for (mode, text) in [
                    (SelectionMode::Replace, "Replace"),
                    (SelectionMode::Add, "Add"),
                    (SelectionMode::Toggle, "Toggle"),
                ] {
                    focus_outline(ui.selectable_value(&mut editor.selection_mode, mode, text));
                }
            });
        focus_outline(combo.response);
        if named_button(
            ui.button("Clear key selection"),
            "Clear animation key selection",
        )
        .clicked()
        {
            editor.cancel();
        }
        ui.small("Shift adds · Ctrl toggles. Selection mode also works from the keyboard.");
    });
    let combo = egui::ComboBox::new("exact_animation_key", "Select exact animation key")
        .selected_text("Select exact key…")
        .width(158.0)
        .height(220.0)
        .show_ui(ui, |ui| {
            for row in tracks {
                for key in &row.keys {
                    let label = format!("{} · {}", row.label, key.frame());
                    let is_selected = editor
                        .selection
                        .iter()
                        .any(|source| source.track == row.track && source.key == *key);
                    if named_button(
                        ui.selectable_label(is_selected, &label),
                        &format!("Select animation key {label}"),
                    )
                    .clicked()
                    {
                        selected = Some((
                            row.track.clone(),
                            key.clone(),
                            editor
                                .selection_mode
                                .with_modifiers(ui.input(|input| input.modifiers)),
                        ));
                    }
                }
            }
        });
    focus_outline(combo.response);
    selected
}

impl EzeeApp {
    pub(crate) fn smoke_timeline_drag(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = timeline_pointer_fixture()?;
        self.sync_draft();
        self.keyframe_editor.cancel();
        self.keyframe_editor.object_filter = ObjectFilter::All;
        self.keyframe_editor.property_filter = PropertyFilter::All;
        let ctx = egui::Context::default();
        let none = egui::Modifiers::NONE;
        let _ = timeline_pointer_frame(
            &ctx,
            &self.scene,
            &mut self.keyframe_editor,
            vec![],
            none,
            true,
        );
        let layout = timeline_pointer_frame(
            &ctx,
            &self.scene,
            &mut self.keyframe_editor,
            vec![],
            none,
            true,
        );
        let first = layout.rows.first().ok_or("timeline has no rows")?;
        let last = layout.rows.last().ok_or("timeline has no rows")?;
        let anchor = egui::pos2(frame_x(8.0, first.plot, 0.0, 40.0), first.plot.top() + 1.0);
        let corner = egui::pos2(
            frame_x(22.0, last.plot, 0.0, 40.0),
            last.plot.bottom() - 1.0,
        );
        if !layout.viewport.contains(anchor) || !layout.viewport.contains(corner) {
            return Err("timeline box endpoints must be in the visible plot viewport".into());
        }
        let before = self.scene.summary()?;
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        for (position, pressed) in [(anchor, Some(true)), (corner, None), (corner, Some(false))] {
            let _ = timeline_pointer_frame(
                &ctx,
                &self.scene,
                &mut self.keyframe_editor,
                timeline_pointer_events(position, pressed, none),
                none,
                true,
            );
        }
        if self.keyframe_editor.selection.len() != 4 || self.keyframe_editor.dirty() {
            return Err(
                "pointer box selection failed to select transform, shape and property keys".into(),
            );
        }
        let selected = self.keyframe_editor.selection.clone();
        let press = egui::pos2(frame_x(10.0, first.plot, 0.0, 40.0), first.plot.center().y);
        let destination = egui::pos2(frame_x(15.0, first.plot, 0.0, 40.0), first.plot.center().y);
        for (position, pressed) in [
            (press, Some(true)),
            (destination, None),
            (destination, Some(false)),
        ] {
            let _ = timeline_pointer_frame(
                &ctx,
                &self.scene,
                &mut self.keyframe_editor,
                timeline_pointer_events(position, pressed, none),
                none,
                true,
            );
        }
        if self.keyframe_editor.preview_scene(&self.scene).is_none()
            || self.scene.summary()? != before
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
        {
            return Err(format!("pointer drag preview failed: candidate={}, scene_preserved={}, journal_preserved={}, selected={}, session={}, retime={}, error={:?}",
                self.keyframe_editor.preview_scene(&self.scene).is_some(), self.scene.summary()? == before,
                serde_json::to_value(self.scene.command_log_file()?)? == journal,
                self.keyframe_editor.selection.len(), self.keyframe_editor.timeline.is_some(),
                self.keyframe_editor.retime.is_some(), self.keyframe_editor.error).into());
        }
        self.keyframe_editor.cancel_timeline(&self.scene);
        if self.keyframe_editor.selection != selected || self.keyframe_editor.dirty() {
            return Err("pointer drag Cancel failed to restore selection".into());
        }
        for (position, pressed) in [
            (press, Some(true)),
            (destination, None),
            (destination, Some(false)),
        ] {
            let _ = timeline_pointer_frame(
                &ctx,
                &self.scene,
                &mut self.keyframe_editor,
                timeline_pointer_events(position, pressed, none),
                none,
                true,
            );
        }
        let expected = self
            .keyframe_editor
            .retime
            .as_ref()
            .ok_or("pointer drag did not stage retime")?
            .destinations(&self.scene)?;
        self.commit_keyframe_edit(false);
        if self.keyframe_editor.dirty()
            || self.scene.current_frame != 20.0
            || expected.iter().any(|source| {
                read_key(&self.scene, &source.track, source.key.frame()).as_ref()
                    != Some(&source.key)
            })
        {
            return Err(format!("pointer drag Apply failed: {}", self.status).into());
        }
        let after = self.scene.digest()?;
        self.action(crate::Action::Undo);
        if self.scene.digest()? != before["digest"] {
            return Err("pointer drag was not one undo step".into());
        }
        self.action(crate::Action::Redo);
        if self.scene.digest()? != after {
            return Err("pointer drag redo changed key snapshots".into());
        }
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("timeline-drag.ezee");
        if !self.save_to(path.clone()) || Scene::open(path)?.digest()? != after {
            return Err("pointer drag result failed Save/reopen".into());
        }
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.frame_selected();
        self.status = "Timeline box/drag: pointer selection, live preview, Cancel, one-step history and Save verified".into();
        Ok(())
    }

    pub(crate) fn smoke_multi_key_scale(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.sync_draft();
        self.mode = crate::SelectionMode::Object;
        self.execute(Command::CreateCube {
            name: "Pivot time scaling".into(),
            size: 2.0,
        });
        self.execute(Command::SetAnimationSettings {
            settings: ezee_core::AnimationSettings {
                frame_start: 0.0,
                frame_end: 12.0,
                frame_rate: 24.0,
            },
        });
        for (frame, x) in [(0.0, 0.0), (10.0, 2.0), (20.0, 4.0)] {
            self.execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame,
                    transform: ezee_core::Transform {
                        translation: [x, 0.0, 0.0],
                        ..Default::default()
                    },
                    interpolation: Interpolation::Step,
                },
            });
        }
        self.execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Scaled weight".into(),
        });
        let shape = self.scene.object(ObjectId(1))?.shape_keys[0].id;
        self.execute(Command::SetShapeKeyKeyframe {
            object_id: ObjectId(1),
            shape_key_id: shape,
            frame: 5.0,
            weight: 0.75,
            interpolation: Interpolation::Linear,
        });
        let source_rows = rows(&self.scene, ObjectFilter::All, PropertyFilter::All);
        for row in &source_rows {
            for key in &row.keys {
                self.keyframe_editor.change_selection(
                    &self.scene,
                    row.track.clone(),
                    key.clone(),
                    SelectionMode::Add,
                )?;
            }
        }
        self.keyframe_editor.start_scale(&self.scene, 10.0, -1.0)?;
        let before = self.scene.summary()?;
        let frame = self.scene.current_frame;
        let settings = self.scene.animation_settings.clone();
        let expected = self
            .keyframe_editor
            .retime
            .as_ref()
            .unwrap()
            .destinations(&self.scene)?;
        self.keyframe_editor.preview_retime(&self.scene)?;
        if self.keyframe_editor.preview_scene(&self.scene).is_none()
            || self.scene.summary()? != before
            || !self.has_pending_drafts()
        {
            return Err(
                "time scaling preview changed the committed document or bypassed guards".into(),
            );
        }
        self.keyframe_editor.retime.as_mut().unwrap().scale = 0.0;
        self.commit_keyframe_edit(false);
        if self.scene.summary()? != before
            || self.keyframe_editor.preview_scene(&self.scene).is_some()
        {
            return Err("zero scale published or kept stale preview".into());
        }
        self.keyframe_editor.retime.as_mut().unwrap().scale = -1.0;
        self.keyframe_editor.preview_retime(&self.scene)?;
        self.keyframe_editor.cancel();
        if self.scene.summary()? != before || self.has_pending_drafts() {
            return Err("time scale Cancel changed the committed document".into());
        }
        for row in &source_rows {
            for key in &row.keys {
                self.keyframe_editor.change_selection(
                    &self.scene,
                    row.track.clone(),
                    key.clone(),
                    SelectionMode::Add,
                )?;
            }
        }
        self.keyframe_editor.start_scale(&self.scene, 10.0, -1.0)?;
        self.keyframe_editor.preview_retime(&self.scene)?;
        self.commit_keyframe_edit(false);
        if self.keyframe_editor.dirty()
            || self.scene.current_frame != frame
            || self.scene.animation_settings != settings
            || expected.iter().any(|source| {
                read_key(&self.scene, &source.track, source.key.frame()).as_ref()
                    != Some(&source.key)
            })
        {
            return Err(format!("time reversal/pivot apply failed: {}", self.status).into());
        }
        let after = self.scene.digest()?;
        self.action(crate::Action::Undo);
        if self.scene.digest()? != before["digest"] {
            return Err("time scaling did not undo in one step".into());
        }
        self.action(crate::Action::Redo);
        if self.scene.digest()? != after {
            return Err("time scaling redo changed snapshots".into());
        }
        self.keyframe_editor.cancel();
        for source in expected {
            self.keyframe_editor.change_selection(
                &self.scene,
                source.track,
                source.key,
                SelectionMode::Add,
            )?;
        }
        self.keyframe_editor.start_scale(&self.scene, 10.0, 0.5)?;
        let dir = tempfile::tempdir()?;
        let before_save = self.scene.summary()?;
        if self.save_to(dir.path().join("missing/time-scale.ezee"))
            || self.scene.summary()? != before_save
            || !self.keyframe_editor.dirty()
        {
            return Err("failed Save consumed the time scale draft".into());
        }
        let path = dir.path().join("time-scale.ezee");
        if !self.save_to(path.clone())
            || self.has_pending_drafts()
            || self.scene.current_frame != frame
            || self.scene.animation_settings != settings
        {
            return Err("Save did not publish time scaling atomically".into());
        }
        if Scene::open(path)?.digest()? != self.scene.digest()? {
            return Err("time scaled scene changed on reopen".into());
        }
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.frame_selected();
        self.status = "Time scaling: pivot, reversal, preview/Cancel, invalid input, one-step history and Save verified".into();
        Ok(())
    }

    pub(crate) fn smoke_multi_key_retime(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.sync_draft();
        self.mode = crate::SelectionMode::Object;
        self.execute(Command::CreateCube {
            name: "Multi-key retime".into(),
            size: 2.0,
        });
        for (frame, x) in [(0.0, 0.0), (10.0, 2.0), (30.0, 4.0)] {
            self.execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame,
                    transform: ezee_core::Transform {
                        translation: [x, 0.0, 0.0],
                        ..Default::default()
                    },
                    interpolation: Interpolation::Linear,
                },
            });
        }
        self.execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Stretch".into(),
        });
        let shape = self.scene.object(ObjectId(1))?.shape_keys[0].id;
        self.execute(Command::SetShapeKeyKeyframe {
            object_id: ObjectId(1),
            shape_key_id: shape,
            frame: 5.25,
            weight: 0.5,
            interpolation: Interpolation::Step,
        });
        let transform_track = Track {
            object: ObjectId(1),
            property: Property::Transform,
        };
        let shape_track = Track {
            object: ObjectId(1),
            property: Property::ShapeKey(shape),
        };
        let sources = [
            (transform_track.clone(), 0.0),
            (transform_track.clone(), 10.0),
            (shape_track.clone(), 5.25),
        ];
        for (track, frame) in &sources {
            let key =
                read_key(&self.scene, track, *frame).ok_or("multi-key smoke source missing")?;
            self.keyframe_editor.change_selection(
                &self.scene,
                track.clone(),
                key,
                SelectionMode::Add,
            )?;
        }
        self.keyframe_editor.start_retime(&self.scene, 10.0)?;
        let before = self.scene.summary()?;
        let before_frame = self.scene.current_frame;
        let before_settings = self.scene.animation_settings.clone();
        let journal = serde_json::to_value(self.scene.command_log_file()?)?;
        self.keyframe_editor.preview_retime(&self.scene)?;
        if !self.has_pending_drafts()
            || self.keyframe_editor.preview_scene(&self.scene).is_none()
            || self.scene.summary()? != before
            || serde_json::to_value(self.scene.command_log_file()?)? != journal
        {
            return Err("multi-key preview mutated the document or bypassed draft guards".into());
        }
        let editor_state = crate::EditorState {
            dirty: self.is_dirty(),
            pending_drafts: self.has_pending_drafts(),
            pending_document_action: false,
            active_render_jobs: 0,
        };
        let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
            "project_id":self.scene.project_id,"expected_revision":self.scene.revision,"commands":[{"command":"scene.rename","args":{"object_id":1,"name":"Blocked"}}]
        }}).to_string();
        let response: serde_json::Value = serde_json::from_str(&crate::agent_bridge::dispatch(
            &mut self.scene,
            &request,
            &editor_state,
        ))?;
        if response["error"]["data"]["code"] != "ui_busy" || self.scene.summary()? != before {
            return Err("multi-key draft bypassed the live agent guard".into());
        }
        self.keyframe_editor.cancel();
        if self.has_pending_drafts()
            || self.keyframe_editor.preview_scene(&self.scene).is_some()
            || self.scene.summary()? != before
        {
            return Err("multi-key Cancel changed the document".into());
        }
        for (track, frame) in &sources {
            let key = read_key(&self.scene, track, *frame)
                .ok_or("multi-key smoke source missing after Cancel")?;
            self.keyframe_editor.change_selection(
                &self.scene,
                track.clone(),
                key,
                SelectionMode::Add,
            )?;
        }
        self.keyframe_editor.start_retime(&self.scene, 10.0)?;
        self.keyframe_editor.preview_retime(&self.scene)?;
        self.keyframe_editor.retime.as_mut().unwrap().offset = 20.0;
        self.commit_keyframe_edit(false);
        if self.scene.summary()? != before
            || self.keyframe_editor.preview_scene(&self.scene).is_some()
        {
            return Err(
                "multi-key collision replaced an unselected key or retained stale pixels".into(),
            );
        }
        self.keyframe_editor.retime.as_mut().unwrap().offset = 10.0;
        self.keyframe_editor.preview_retime(&self.scene)?;
        let expected = self
            .keyframe_editor
            .retime
            .as_ref()
            .unwrap()
            .destinations(&self.scene)?;
        self.commit_keyframe_edit(false);
        if self.keyframe_editor.dirty()
            || self.scene.current_frame != before_frame
            || self.scene.animation_settings != before_settings
            || expected.iter().any(|source| {
                read_key(&self.scene, &source.track, source.key.frame()).as_ref()
                    != Some(&source.key)
            })
        {
            return Err(format!("multi-key apply failed: {}", self.status).into());
        }
        let after = self.scene.digest()?;
        self.action(crate::Action::Undo);
        if self.scene.digest()? != before["digest"] {
            return Err("multi-key batch did not undo in one step".into());
        }
        self.action(crate::Action::Redo);
        if self.scene.digest()? != after {
            return Err("multi-key batch redo changed key values".into());
        }
        self.keyframe_editor.cancel();
        for source in &expected {
            self.keyframe_editor.change_selection(
                &self.scene,
                source.track.clone(),
                source.key.clone(),
                SelectionMode::Add,
            )?;
        }
        self.keyframe_editor.start_retime(&self.scene, 0.25)?;
        let dir = tempfile::tempdir()?;
        let before_save = self.scene.summary()?;
        if self.save_to(dir.path().join("missing/retime.ezee"))
            || self.scene.summary()? != before_save
            || !self.keyframe_editor.dirty()
        {
            return Err("failed save consumed the multi-key draft".into());
        }
        if !self.save_to(dir.path().join("retime.ezee")) || self.has_pending_drafts() {
            return Err("Save did not publish the multi-key draft".into());
        }
        let after_save = self.scene.digest()?;
        if Scene::open(dir.path().join("retime.ezee"))?.digest()? != after_save {
            return Err("saved multi-key document changed on reopen".into());
        }
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.frame_selected();
        self.status = "Multi-key retime: selection, preview, collisions, overlap, one-step history and Save verified".into();
        Ok(())
    }

    fn smoke_duplicate_key(
        &mut self,
        track: &Track,
        source_frame: f32,
        destination: f32,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let original =
            read_key(&self.scene, track, source_frame).ok_or("duplicate source missing")?;
        let mut expected = original.clone();
        *expected.frame_mut() = destination;
        self.keyframe_editor
            .select(&self.scene, track.clone(), original.clone());
        self.keyframe_editor
            .start_duplicate(&self.scene, destination)?;
        let before = self.scene.summary()?;
        self.keyframe_editor.preview_duplicate(&self.scene)?;
        if self.scene.summary()? != before
            || self.keyframe_editor.preview_scene(&self.scene).is_none()
            || !self.has_pending_drafts()
        {
            return Err("duplicate preview mutated the scene or bypassed draft guards".into());
        }
        *self
            .keyframe_editor
            .selected
            .as_mut()
            .unwrap()
            .edited
            .frame_mut() = source_frame;
        self.commit_keyframe_edit(false);
        if self.scene.summary()? != before
            || self.keyframe_editor.preview_scene(&self.scene).is_some()
        {
            return Err("duplicate replaced its source or published stale preview".into());
        }
        *self
            .keyframe_editor
            .selected
            .as_mut()
            .unwrap()
            .edited
            .frame_mut() = destination;
        self.keyframe_editor.preview_duplicate(&self.scene)?;
        self.commit_keyframe_edit(false);
        if self.keyframe_editor.dirty()
            || read_key(&self.scene, track, source_frame) != Some(original.clone())
            || read_key(&self.scene, track, destination) != Some(expected.clone())
        {
            return Err(format!("duplicate commit failed: {}", self.status).into());
        }
        let after = self.scene.digest()?;
        self.action(crate::Action::Undo);
        if self.scene.digest()? != before["digest"]
            || read_key(&self.scene, track, source_frame) != Some(original)
            || read_key(&self.scene, track, destination).is_some()
        {
            return Err("duplicate did not undo in one step".into());
        }
        self.action(crate::Action::Redo);
        if self.scene.digest()? != after
            || read_key(&self.scene, track, destination) != Some(expected)
        {
            return Err("duplicate redo changed copied values".into());
        }
        Ok(())
    }

    pub(crate) fn smoke_property_timeline(
        &mut self,
        target: &PropertyTarget,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        let track = rows(&self.scene, ObjectFilter::All, PropertyFilter::All)
            .into_iter()
            .find(|row| row.track.property == Property::Keyed(target.clone()))
            .ok_or("property track absent from key editor")?
            .track;
        let key = read_key(&self.scene, &track, 12.0).ok_or("missing keyed property")?;
        self.keyframe_editor.select(&self.scene, track.clone(), key);
        let KeyValue::Property(key) = &mut self.keyframe_editor.selected.as_mut().unwrap().edited
        else {
            unreachable!()
        };
        key.frame = 13.25;
        key.interpolation = Interpolation::Step;
        let before = self.scene.digest()?;
        self.commit_keyframe_edit(false);
        if read_key(&self.scene, &track, 12.0).is_some()
            || read_key(&self.scene, &track, 13.25).is_none()
            || self.keyframe_editor.dirty()
        {
            return Err("property key retime failed".into());
        }
        self.action(crate::Action::Undo);
        if self.scene.digest()? != before {
            return Err("property key retime undo failed".into());
        }
        self.action(crate::Action::Redo);
        let key = read_key(&self.scene, &track, 13.25).ok_or("property key retime redo failed")?;
        self.keyframe_editor.select(&self.scene, track.clone(), key);
        self.commit_keyframe_edit(true);
        if read_key(&self.scene, &track, 13.25).is_some() {
            return Err("property key timeline deletion failed".into());
        }
        self.action(crate::Action::Undo);
        self.smoke_duplicate_key(&track, 13.25, 18.25)?;
        Ok(())
    }

    pub(crate) fn smoke_keyframes(
        &mut self,
    ) -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
        self.scene = Scene::default();
        self.sync_draft();
        self.mode = crate::SelectionMode::Object;
        self.execute(Command::CreateCube {
            name: "Animated cube".into(),
            size: 2.0,
        });
        self.execute(Command::SetAnimationSettings {
            settings: ezee_core::AnimationSettings {
                frame_start: 0.0,
                frame_end: 24.0,
                frame_rate: 24.0,
            },
        });
        for (frame, x) in [(0.0, 0.0), (12.0, 1.5), (24.0, 0.0)] {
            self.execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame,
                    transform: ezee_core::Transform {
                        translation: [x, 0.0, 0.0],
                        ..Default::default()
                    },
                    interpolation: Interpolation::Linear,
                },
            });
        }
        self.execute(Command::AddShapeKey {
            object_id: ObjectId(1),
            name: "Lift".into(),
        });
        let shape = self.scene.object(ObjectId(1))?.shape_keys[0].id;
        self.execute(Command::SetShapeKeyVertices {
            object_id: ObjectId(1),
            shape_key_id: shape,
            vertices: vec![ezee_core::ShapeKeyVertex {
                vertex_id: ezee_core::ComponentId(7),
                position: [1.0, 1.0, 2.0],
            }],
        });
        for (frame, weight) in [(0.0, 0.0), (12.0, 1.0), (24.0, 0.0)] {
            self.execute(Command::SetShapeKeyKeyframe {
                object_id: ObjectId(1),
                shape_key_id: shape,
                frame,
                weight,
                interpolation: Interpolation::Linear,
            });
        }
        self.execute(Command::SetFrame { frame: 12.0 });
        let track = Track {
            object: ObjectId(1),
            property: Property::Transform,
        };
        let key = read_key(&self.scene, &track, 12.0).ok_or("missing transform key")?;
        self.keyframe_editor.select(&self.scene, track.clone(), key);
        *self
            .keyframe_editor
            .selected
            .as_mut()
            .unwrap()
            .edited
            .frame_mut() = 13.25;
        let before = self.scene.summary()?;
        if !self.has_pending_drafts() || !self.is_dirty() {
            return Err("key draft bypassed document tracking".into());
        }
        let editor = crate::EditorState {
            dirty: self.is_dirty(),
            pending_drafts: self.has_pending_drafts(),
            pending_document_action: false,
            active_render_jobs: 0,
        };
        let request =
            serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
                "project_id":self.scene.project_id,"expected_revision":self.scene.revision,
                "commands":[{"command":"scene.rename","args":{"object_id":1,"name":"Blocked"}}]
            }})
            .to_string();
        let response: serde_json::Value = serde_json::from_str(&crate::agent_bridge::dispatch(
            &mut self.scene,
            &request,
            &editor,
        ))?;
        if response["error"]["data"]["code"] != "ui_busy" || self.scene.summary()? != before {
            return Err("key draft did not block live-agent writes".into());
        }
        self.commit_keyframe_edit(false);
        if read_key(&self.scene, &track, 13.25).is_none() || self.keyframe_editor.dirty() {
            return Err(self.status.clone().into());
        }
        self.action(crate::Action::Undo);
        if self.scene.digest()? != before["digest"] {
            return Err("key edit undo failed".into());
        }
        self.action(crate::Action::Redo);
        let key = read_key(&self.scene, &track, 13.25).ok_or("key edit redo failed")?;
        self.keyframe_editor.select(&self.scene, track.clone(), key);
        *self
            .keyframe_editor
            .selected
            .as_mut()
            .unwrap()
            .edited
            .frame_mut() = 14.5;
        let dir = tempfile::tempdir()?;
        let before_save = self.scene.summary()?;
        if self.save_to(dir.path().join("missing/failure.ezee"))
            || self.scene.summary()? != before_save
            || !self.keyframe_editor.dirty()
        {
            return Err("failed save consumed key draft".into());
        }
        if !self.save_to(dir.path().join("key.ezee"))
            || self.has_pending_drafts()
            || self.is_dirty()
            || read_key(&self.scene, &track, 14.5).is_none()
        {
            return Err("save did not commit key draft".into());
        }
        self.scene = Scene::open(dir.path().join("key.ezee"))?;
        self.sync_draft();
        let shape_track = Track {
            object: ObjectId(1),
            property: Property::ShapeKey(shape),
        };
        let key = read_key(&self.scene, &shape_track, 12.0).ok_or("missing shape key")?;
        self.keyframe_editor
            .select(&self.scene, shape_track.clone(), key);
        let KeyValue::Shape(key) = &mut self.keyframe_editor.selected.as_mut().unwrap().edited
        else {
            unreachable!()
        };
        key.weight = 0.8;
        key.interpolation = Interpolation::Step;
        self.commit_keyframe_edit(false);
        self.commit_keyframe_edit(true);
        if read_key(&self.scene, &shape_track, 12.0).is_some() {
            return Err("key deletion failed".into());
        }
        self.action(crate::Action::Undo);
        self.smoke_duplicate_key(&track, 14.5, 18.25)?;
        self.smoke_duplicate_key(&shape_track, 12.0, 18.25)?;
        let key = read_key(&self.scene, &shape_track, 12.0).ok_or("key deletion undo failed")?;
        self.keyframe_editor
            .select(&self.scene, shape_track.clone(), key);
        self.frame_selected();
        self.document_path = None;
        self.path = "untitled.ezee".into();
        self.status =
            "Key editor: duplicate, preview, retime, values, delete, undo, save and agent guards verified".into();
        Ok(())
    }

    fn keyframe_edit_blocked(&self) -> bool {
        self.components.dirty()
            || self.shape_editor.active().is_some()
            || self.draft_dirty
            || !self.modifier_drafts.is_empty()
            || !self.transform_modifier_drafts.is_empty()
            || self.simple_deform_drafts.dirty()
            || self.uv_editor.dirty()
            || !self.material_drafts.is_empty()
            || self.property_animation.dirty()
            || self.render_dirty
            || self.light_presets.dirty()
            || self.animation_dirty
            || self.modeling_preview_pending()
            || self.document_guard.pending.is_some()
            || self.drag.is_some()
    }

    /// Show the small persisted action/clip library beside the dope sheet.
    /// Library edits are committed immediately through the normal guarded
    /// command route; there is no second native-only data path.
    fn animation_library_panel(&mut self, ui: &mut egui::Ui, blocked: bool, own_dirty: bool) {
        let actions = self.scene.animation_actions().to_vec();
        let clips = self.scene.animation_clips().to_vec();
        if self.keyframe_editor.library_action_source.is_empty() {
            if let Some(action) = actions.first() {
                self.keyframe_editor.library_action_source = action.name.clone();
            }
        }
        if self.keyframe_editor.library_clip_action.is_empty() {
            if let Some(action) = actions.first() {
                self.keyframe_editor.library_clip_action = action.name.clone();
            }
        }
        if self.keyframe_editor.library_clip_frame_end
            <= self.keyframe_editor.library_clip_frame_start
        {
            self.keyframe_editor.library_clip_frame_end = 24.0;
            self.keyframe_editor.library_clip_action_frame_end = 24.0;
        }

        let active_object = self.scene.selection().active_object;
        let mut add_action = false;
        let mut duplicate_action = false;
        let mut assign_action = false;
        let mut add_clip = false;
        ui.collapsing("Animation Library", |ui| {
            ui.small("Reusable actions and clips are saved in the .ezee project and are available to agents through the same commands.");
            if actions.is_empty() {
                ui.weak("No actions yet. Key a transform or shape key, then capture it below.");
            } else {
                ui.label(RichText::new("Actions").small().color(ACCENT));
                for action in &actions {
                    let transform_count: usize = action.transform_tracks.iter().map(|track| track.keyframes.len()).sum();
                    let shape_count: usize = action.shape_key_tracks.iter().map(|track| track.keyframes.len()).sum();
                    ui.horizontal(|ui| {
                        ui.selectable_value(
                            &mut self.keyframe_editor.library_action_source,
                            action.name.clone(),
                            &action.name,
                        );
                        ui.small(format!("{transform_count} transform · {shape_count} shape keys"));
                    });
                }
            }
            let enabled = !blocked && !own_dirty;
            ui.add_enabled_ui(enabled, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Capture active tracks as");
                    let previous = self.keyframe_editor.library_action_name.clone();
                    named_text(
                        ui.text_edit_singleline(&mut self.keyframe_editor.library_action_name),
                        "Animation action name",
                        &previous,
                        &self.keyframe_editor.library_action_name,
                    );
                    add_action = named_button(
                        ui.add_enabled(active_object.is_some(), egui::Button::new("Add action")),
                        "Create reusable animation action from active object keyframes",
                    ).clicked();
                });
                if active_object.is_none() {
                    ui.small("Select an object with transform or shape-key keys first.");
                }
                if !actions.is_empty() {
                    ui.horizontal_wrapped(|ui| {
                        ui.label("Duplicate selected as");
                        let previous = self.keyframe_editor.library_duplicate_name.clone();
                        named_text(
                            ui.text_edit_singleline(&mut self.keyframe_editor.library_duplicate_name),
                            "Duplicated animation action name",
                            &previous,
                            &self.keyframe_editor.library_duplicate_name,
                        );
                        duplicate_action = named_button(
                            ui.add_enabled(
                                !self.keyframe_editor.library_action_source.trim().is_empty(),
                                egui::Button::new("Duplicate action"),
                            ),
                            "Duplicate selected reusable animation action",
                        ).clicked();
                        assign_action = named_button(
                            ui.add_enabled(
                                active_object.is_some()
                                    && !self.keyframe_editor.library_action_source.trim().is_empty(),
                                egui::Button::new("Assign to active"),
                            ),
                            "Assign selected reusable action to the active object",
                        ).clicked();
                    });
                }
            });

            ui.separator();
            ui.label(RichText::new("Clips").small().color(ACCENT));
            if clips.is_empty() {
                ui.weak("No clips yet.");
            } else {
                for clip in &clips {
                    ui.horizontal(|ui| {
                        ui.label(&clip.name);
                        ui.small(format!("{} · {:.1}–{:.1}{}", clip.action, clip.frame_start, clip.frame_end, if clip.looped { " · loop" } else { "" }));
                    });
                }
            }
            ui.add_enabled_ui(enabled && !actions.is_empty(), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label("Action");
                    let selected = if self.keyframe_editor.library_clip_action.is_empty() {
                        "Choose action"
                    } else {
                        self.keyframe_editor.library_clip_action.as_str()
                    };
                    let combo = egui::ComboBox::from_id_salt("animation_library_clip_action")
                        .selected_text(selected)
                        .show_ui(ui, |ui| {
                            for action in &actions {
                                ui.selectable_value(
                                    &mut self.keyframe_editor.library_clip_action,
                                    action.name.clone(),
                                    &action.name,
                                );
                            }
                        });
                    focus_outline(combo.response);
                    ui.label("Name");
                    let previous = self.keyframe_editor.library_clip_name.clone();
                    named_text(
                        ui.text_edit_singleline(&mut self.keyframe_editor.library_clip_name),
                        "Animation clip name",
                        &previous,
                        &self.keyframe_editor.library_clip_name,
                    );
                });
                ui.horizontal_wrapped(|ui| {
                    named_number(
                        ui.add(egui::DragValue::new(&mut self.keyframe_editor.library_clip_frame_start).speed(0.25).prefix("Clip start ")),
                        "Clip start frame",
                        f64::from(self.keyframe_editor.library_clip_frame_start),
                    );
                    named_number(
                        ui.add(egui::DragValue::new(&mut self.keyframe_editor.library_clip_frame_end).speed(0.25).prefix("Clip end ")),
                        "Clip end frame",
                        f64::from(self.keyframe_editor.library_clip_frame_end),
                    );
                    named_number(
                        ui.add(egui::DragValue::new(&mut self.keyframe_editor.library_clip_action_frame_start).speed(0.25).prefix("Action start ")),
                        "Action start frame",
                        f64::from(self.keyframe_editor.library_clip_action_frame_start),
                    );
                    named_number(
                        ui.add(egui::DragValue::new(&mut self.keyframe_editor.library_clip_action_frame_end).speed(0.25).prefix("Action end ")),
                        "Action end frame",
                        f64::from(self.keyframe_editor.library_clip_action_frame_end),
                    );
                    crate::named_checkbox(
                        ui.checkbox(&mut self.keyframe_editor.library_clip_looped, "Loop"),
                        "Loop animation clip",
                        self.keyframe_editor.library_clip_looped,
                    );
                    add_clip = named_button(
                        ui.add_enabled(
                            !self.keyframe_editor.library_clip_action.trim().is_empty(),
                            egui::Button::new("Add clip"),
                        ),
                        "Create reusable animation clip",
                    ).clicked();
                });
            });
        });

        if add_action {
            let result = active_object
                .ok_or_else(|| EzeeError::InvalidArgument("select an active object first".into()))
                .and_then(|object_id| {
                    action_from_object(
                        &self.scene,
                        object_id,
                        self.keyframe_editor.library_action_name.trim().to_owned(),
                    )
                });
            match result {
                Ok(action) => {
                    let revision = self.scene.revision;
                    self.execute(Command::AddAnimationAction { action });
                    if self.scene.revision != revision {
                        self.keyframe_editor.library_action_name.clear();
                    }
                }
                Err(error) => self.keyframe_editor.error = Some(error.to_string()),
            }
        }
        if duplicate_action {
            let source = self.keyframe_editor.library_action_source.trim().to_owned();
            let name = self
                .keyframe_editor
                .library_duplicate_name
                .trim()
                .to_owned();
            if source.is_empty() || name.is_empty() {
                self.keyframe_editor.error =
                    Some("Choose an action and enter a destination name.".into());
            } else {
                let revision = self.scene.revision;
                self.execute(Command::DuplicateAnimationAction { source, name });
                if self.scene.revision != revision {
                    self.keyframe_editor.library_duplicate_name.clear();
                }
            }
        }
        if assign_action {
            if let Some(object_id) = active_object {
                let action = self.keyframe_editor.library_action_source.trim().to_owned();
                self.execute(Command::AssignAnimationAction { object_id, action });
            }
        }
        if add_clip {
            let clip = AnimationClip {
                name: self.keyframe_editor.library_clip_name.trim().to_owned(),
                action: self.keyframe_editor.library_clip_action.trim().to_owned(),
                frame_start: self.keyframe_editor.library_clip_frame_start,
                frame_end: self.keyframe_editor.library_clip_frame_end,
                action_frame_start: self.keyframe_editor.library_clip_action_frame_start,
                action_frame_end: self.keyframe_editor.library_clip_action_frame_end,
                looped: self.keyframe_editor.library_clip_looped,
            };
            let revision = self.scene.revision;
            self.execute(Command::AddAnimationClip { clip });
            if self.scene.revision != revision {
                self.keyframe_editor.library_clip_name.clear();
            }
        }
    }

    pub(crate) fn animation_editor(&mut self, ui: &mut egui::Ui) {
        let focus_start = ui.next_widget_position();
        self.keyframe_editor
            .guard_timeline_input(ui.ctx(), &self.scene);
        if keyframe_owns_keyboard_focus(ui.ctx())
            && !ui.memory(|memory| memory.any_popup_open())
            && ui.input_mut(|input| input.consume_key(egui::Modifiers::NONE, egui::Key::Escape))
        {
            self.keyframe_editor.cancel();
        }
        self.keyframe_editor.reconcile(&self.scene);
        let draft_before = self.keyframe_editor.selected.clone();
        let retime_before = self.keyframe_editor.retime.clone();
        let own_dirty = self.keyframe_editor.dirty();
        let blocked = self.keyframe_edit_blocked();
        let mut select_key = None;
        let mut go_to = None;
        let mut apply = false;
        let mut remove = false;
        let mut reset = false;
        let mut duplicate = false;
        let mut preview_duplicate = false;
        let mut retime = false;
        let mut preview_retime = false;
        ui.separator();
        self.animation_library_panel(ui, blocked, own_dirty);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new("KEYFRAME EDITOR").small().color(ACCENT));
            ui.add_enabled_ui(!own_dirty, |ui| {
                let filter_label = match self.keyframe_editor.object_filter {
                    ObjectFilter::Active => "Active object".into(),
                    ObjectFilter::All => "All objects".into(),
                    ObjectFilter::Object(id) => self
                        .scene
                        .object(id)
                        .map_or_else(|_| "Missing object".into(), |o| o.name.clone()),
                };
                let object_combo = egui::ComboBox::new("key_object_filter", "Key object filter")
                    .selected_text(filter_label)
                    .width(125.0)
                    .show_ui(ui, |ui| {
                        focus_outline(ui.selectable_value(
                            &mut self.keyframe_editor.object_filter,
                            ObjectFilter::Active,
                            "Active object",
                        ));
                        focus_outline(ui.selectable_value(
                            &mut self.keyframe_editor.object_filter,
                            ObjectFilter::All,
                            "All objects",
                        ));
                        for object in self.scene.objects().values() {
                            focus_outline(ui.selectable_value(
                                &mut self.keyframe_editor.object_filter,
                                ObjectFilter::Object(object.id),
                                format!("{} ({})", object.name, object.id.0),
                            ));
                        }
                    });
                focus_outline(object_combo.response);
                let label = match self.keyframe_editor.property_filter {
                    PropertyFilter::All => "All properties",
                    PropertyFilter::Transform => "Transform",
                    PropertyFilter::ShapeKeys => "Shape weights",
                    PropertyFilter::Modifiers => "Modifier values",
                    PropertyFilter::Materials => "Material values",
                };
                let property_combo = egui::ComboBox::new("key_property_filter", "Key property filter")
                    .selected_text(label)
                    .width(115.0)
                    .show_ui(ui, |ui| {
                        focus_outline(ui.selectable_value(
                            &mut self.keyframe_editor.property_filter,
                            PropertyFilter::All,
                            "All properties",
                        ));
                        focus_outline(ui.selectable_value(
                            &mut self.keyframe_editor.property_filter,
                            PropertyFilter::Transform,
                            "Transform",
                        ));
                        focus_outline(ui.selectable_value(
                            &mut self.keyframe_editor.property_filter,
                            PropertyFilter::ShapeKeys,
                            "Shape weights",
                        ));
                        focus_outline(ui.selectable_value(&mut self.keyframe_editor.property_filter, PropertyFilter::Modifiers, "Modifier values"));
                        focus_outline(ui.selectable_value(&mut self.keyframe_editor.property_filter, PropertyFilter::Materials, "Material values"));
                    });
                focus_outline(property_combo.response);
            });
            ui.weak("Gold: transform · Blue: shape · Green: modifier · Pink: material · L: linear · S: step");
        });
        let tracks = rows(
            &self.scene,
            self.keyframe_editor.object_filter,
            self.keyframe_editor.property_filter,
        );
        // Selection survives filter changes so an exact list can add keys on
        // other tracks without discarding already selected, now hidden keys.
        let start = self.scene.animation_settings.frame_start;
        let end = self.scene.animation_settings.frame_end;
        ui.add_enabled_ui(!own_dirty && !blocked, |ui| {
            select_key = selection_controls(ui, &mut self.keyframe_editor, &tracks);
            if let Some((_, key, SelectionMode::Replace)) = &select_key {
                go_to = Some(key.frame());
            }
            retime = named_button(
                ui.add_enabled(
                    !self.keyframe_editor.selection.is_empty(),
                    egui::Button::new("Retime selected keys..."),
                ),
                "Retime selected animation keys",
            )
            .clicked();
        });
        ui.horizontal(|ui| {
            let (response, painter) = ui.allocate_painter(
                egui::vec2(ui.available_width().max(40.0), 17.0),
                egui::Sense::hover(),
            );
            let plot = response.rect.shrink2(egui::vec2(6.0, 0.0));
            for i in 0..=4 {
                let frame = start + (end - start) * i as f32 / 4.0;
                painter.text(
                    egui::pos2(frame_x(frame, plot, start, end), plot.center().y),
                    if i == 0 {
                        egui::Align2::LEFT_CENTER
                    } else if i == 4 {
                        egui::Align2::RIGHT_CENTER
                    } else {
                        egui::Align2::CENTER_CENTER
                    },
                    format!("{frame:.1}"),
                    egui::FontId::monospace(10.0),
                    Color32::from_gray(170),
                );
            }
        });
        if let Some(frame) =
            timeline_tracks(ui, &self.scene, &mut self.keyframe_editor, &tracks, blocked).scrub
        {
            go_to = Some(frame);
        }
        if blocked {
            ui.small(
                "Apply/reset other drafts and resolve dialogs before editing or scrubbing keys.",
            );
        }
        if let Some(draft) = &mut self.keyframe_editor.retime {
            ui.add_enabled_ui(
                !blocked
                    && self
                        .keyframe_editor
                        .timeline
                        .as_ref()
                        .is_none_or(|session| session.gesture.is_none()),
                |ui| {
                    let actions = retime_controls(ui, draft);
                    preview_retime = actions.preview;
                    apply = actions.apply;
                    reset = actions.cancel;
                },
            );
            if let Err(error) = draft.commands(&self.scene) {
                ui.colored_label(Color32::LIGHT_RED, error.to_string());
            }
        } else if let Some(draft) = &mut self.keyframe_editor.selected {
            if draft.mode == KeyEditMode::Duplicate {
                ui.add_enabled_ui(!blocked, |ui| {
                    let actions = duplicate_controls(ui, draft);
                    preview_duplicate = actions.preview;
                    apply = actions.apply;
                    reset = actions.cancel;
                });
                if let Err(error) = draft.commands(&self.scene) {
                    ui.colored_label(Color32::LIGHT_RED, error.to_string());
                }
            } else {
                ui.add_enabled_ui(!blocked, |ui| {
                ui.horizontal_wrapped(|ui| {
                    let label = tracks
                        .iter()
                        .find(|row| row.track == draft.track)
                        .map_or("Selected track", |row| row.label.as_str());
                    ui.label(format!("{label} · Key {}", draft.original.frame()));
                    key_frame_control(ui, draft.edited.frame_mut());
                    let step_only = matches!(&draft.track.property, Property::Keyed(target) if crate::property_animation::step_required(target));
                    ui.add_enabled_ui(!step_only, |ui| interpolation_ui(ui, &mut draft.edited));
                    let additive_shape = if let Property::ShapeKey(id) = &draft.track.property {
                        self.scene.object(draft.track.object).ok()
                            .and_then(|object| object.shape_keys.iter().find(|shape| shape.id == *id))
                            .is_some_and(|shape| shape.blend_mode == ezee_core::ShapeKeyBlendMode::Additive)
                    } else { false };
                    if let KeyValue::Shape(key) = &mut draft.edited {
                        let label = ui.label("Weight");
                        named_number(
                            ui.add(
                                egui::DragValue::new(&mut key.weight)
                                    .speed(0.01)
                                    .range(if additive_shape { f32::MIN..=f32::MAX } else { 0.0..=1.0 }),
                            )
                            .labelled_by(label.id),
                            "Shape key weight",
                            f64::from(key.weight),
                        );
                    }
                    apply = named_button(
                        ui.add_enabled(draft.dirty(), egui::Button::new("Apply key")),
                        "Apply keyframe edit",
                    )
                        .clicked();
                    reset = named_button(ui.button("Reset key"), "Reset keyframe edit").clicked();
                    remove = named_button(
                        ui.add_enabled(!draft.dirty(), egui::Button::new("Delete key")),
                        "Delete selected keyframe",
                    )
                        .clicked();
                    duplicate = named_button(
                        ui.add_enabled(!draft.dirty(), egui::Button::new("Duplicate key...")),
                        "Duplicate selected keyframe",
                    ).clicked();
                });
                if let KeyValue::Transform(key) = &mut draft.edited {
                    ui.collapsing("Transform values", |ui| {
                        for (label, values, speed) in [
                            ("Position (m)", &mut key.transform.translation, 0.01),
                            (
                                "Rotation (degrees)",
                                &mut key.transform.rotation_degrees,
                                0.5,
                            ),
                            ("Scale", &mut key.transform.scale, 0.01),
                        ] {
                            ui.horizontal(|ui| {
                                let property_label = ui.label(label);
                                for (axis, value) in ["X ", "Y ", "Z "].into_iter().zip(values) {
                                    named_number(
                                        ui.add(egui::DragValue::new(value).speed(speed).prefix(axis)).labelled_by(property_label.id),
                                        &format!("Keyframe {label} {}", axis.trim()),
                                        f64::from(*value),
                                    );
                                }
                            });
                        }
                    });
                }
                if let (Property::Keyed(target), KeyValue::Property(key)) = (&draft.track.property, &mut draft.edited) {
                    ui.horizontal_wrapped(|ui| {
                        ui.label(crate::property_animation::property_label(target));
                        crate::property_animation::value_ui(ui, target, &mut key.value);
                    });
                    if crate::property_animation::step_required(target) {
                        key.interpolation = Interpolation::Step;
                        ui.small("Integer and toggle properties use Step interpolation.");
                    }
                }
            });
                if draft.dirty() {
                    ui.small("Apply key or Save commits one undo step. Reset key discards the edit. Occupied destination frames are preserved.");
                }
            }
        } else {
            ui.weak("Select exact markers to edit one key or retime a selection across tracks. Drag the panel divider to resize.");
        }
        if self.keyframe_editor.selected != draft_before
            || self.keyframe_editor.retime != retime_before
        {
            self.keyframe_editor.preview = None;
            if self
                .keyframe_editor
                .retime_preview
                .as_ref()
                .is_some_and(|preview| self.keyframe_editor.retime.as_ref() != Some(&preview.draft))
            {
                self.keyframe_editor.retime_preview = None;
            }
            if self.keyframe_editor.timeline.is_none() {
                self.keyframe_editor.error = None;
            }
        }
        if let Some(error) = &self.keyframe_editor.error {
            ui.colored_label(Color32::LIGHT_RED, error);
        }
        if reset {
            if self.keyframe_editor.timeline.is_some() {
                self.keyframe_editor.cancel_timeline(&self.scene);
            } else {
                self.keyframe_editor.cancel();
            }
        }
        if duplicate {
            let destination = self
                .keyframe_editor
                .selected
                .as_ref()
                .map_or(0.0, |draft| draft.original.frame() + 1.0);
            if let Err(error) = self
                .keyframe_editor
                .start_duplicate(&self.scene, destination)
            {
                self.keyframe_editor.error = Some(error.to_string());
            }
        }
        if retime {
            if let Err(error) = self.keyframe_editor.start_retime(&self.scene, 1.0) {
                self.keyframe_editor.error = Some(error.to_string());
            }
        }
        if preview_duplicate {
            let _ = self.keyframe_editor.preview_duplicate(&self.scene);
        }
        if preview_retime {
            let _ = self.keyframe_editor.preview_retime(&self.scene);
        }
        if self.keyframe_editor.preview_scene(&self.scene).is_none() {
            self.keyframe_editor.preview = None;
            self.keyframe_editor.retime_preview = None;
        }
        if apply || remove {
            self.commit_keyframe_edit(remove);
        }
        if let Some(frame) = go_to {
            if (start..=end).contains(&frame) {
                self.execute(Command::SetFrame { frame });
            } else {
                self.status =
                    "Selected key is outside playback range; expand the range to scrub it.".into();
            }
        }
        if let Some((track, key, mode)) = select_key {
            if let Err(error) = self
                .keyframe_editor
                .change_selection(&self.scene, track, key, mode)
            {
                self.keyframe_editor.error = Some(error.to_string());
            }
        }
        let focus_rect = egui::Rect::from_min_max(
            focus_start,
            egui::pos2(ui.max_rect().right(), ui.next_widget_position().y),
        );
        ui.ctx()
            .data_mut(|data| data.insert_temp(keyframe_focus_rect_id(), focus_rect));
    }

    fn commit_keyframe_edit(&mut self, remove: bool) {
        if self.keyframe_edit_blocked() {
            self.status =
                "Apply/reset other drafts and resolve dialogs before changing keys".into();
            return;
        }
        if self.keyframe_editor.retime.is_some() {
            if remove {
                self.status = "Apply or cancel the retime draft before deleting keys".into();
                return;
            }
            self.commit_keyframe_retime();
            return;
        }
        let Some(draft) = self.keyframe_editor.selected.clone() else {
            return;
        };
        let commands = if remove {
            if draft.dirty() {
                self.status = "Apply or cancel the key draft before deleting the source key".into();
                return;
            }
            draft.delete_commands(&self.scene)
        } else {
            draft.commands(&self.scene)
        };
        let result = commands.and_then(|commands| {
            self.scene.execute_batch_from(
                self.scene.project_id,
                self.scene.revision,
                commands,
                false,
                ezee_core::CommandOrigin::new(
                    "native",
                    if remove {
                        "animation.delete_key"
                    } else if draft.mode == KeyEditMode::Duplicate {
                        "animation.duplicate_key"
                    } else {
                        "animation.edit_key"
                    },
                ),
            )
        });
        match result {
            Ok(_) => {
                self.keyframe_editor.cancel();
                self.sync_draft();
                if !remove {
                    self.keyframe_editor
                        .select(&self.scene, draft.track, draft.edited);
                }
                self.status = if remove {
                    "Animation key deleted"
                } else if draft.mode == KeyEditMode::Duplicate {
                    "Animation key duplicated"
                } else {
                    "Animation key updated"
                }
                .into();
            }
            Err(error) => {
                self.status = error.to_string();
                self.keyframe_editor.error = Some(error.to_string());
            }
        }
    }

    fn commit_keyframe_retime(&mut self) {
        let Some(draft) = self.keyframe_editor.retime.clone() else {
            return;
        };
        let result = draft.destinations(&self.scene).and_then(|destinations| {
            let commands = self.keyframe_editor.pending_commands(&self.scene)?;
            self.scene.execute_batch_from(
                self.scene.project_id,
                self.scene.revision,
                commands,
                false,
                ezee_core::CommandOrigin::new("native", "animation.retime_keys"),
            )?;
            Ok(destinations)
        });
        match result {
            Ok(destinations) => {
                self.keyframe_editor.cancel();
                self.sync_draft();
                for source in destinations {
                    let _ = self.keyframe_editor.change_selection(
                        &self.scene,
                        source.track,
                        source.key,
                        SelectionMode::Add,
                    );
                }
                self.status = format!(
                    "{} animation keys retimed in one undo step",
                    draft.sources.len()
                );
            }
            Err(error) => {
                self.status = error.to_string();
                self.keyframe_editor.error = Some(error.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_capture_preserves_authored_transform_and_shape_tracks() {
        let scene = timeline_pointer_fixture().unwrap();
        let action = action_from_object(&scene, ObjectId(1), "Walk".into()).unwrap();
        assert_eq!(action.name, "Walk");
        assert_eq!(action.transform_tracks.len(), 1);
        assert_eq!(action.transform_tracks[0].object_id, ObjectId(1));
        assert_eq!(action.transform_tracks[0].keyframes.len(), 2);
        assert_eq!(action.shape_key_tracks.len(), 1);
        assert_eq!(action.shape_key_tracks[0].keyframes.len(), 1);
        assert!(action_from_object(&scene, ObjectId(1), "  ".into()).is_err());
    }

    fn pointer_layout(
        ctx: &egui::Context,
        scene: &Scene,
        editor: &mut KeyframeEditor,
    ) -> TimelineOutput {
        let _ = timeline_pointer_frame(ctx, scene, editor, vec![], egui::Modifiers::NONE, true);
        timeline_pointer_frame(ctx, scene, editor, vec![], egui::Modifiers::NONE, true)
    }

    fn pointer_sequence(
        ctx: &egui::Context,
        scene: &Scene,
        editor: &mut KeyframeEditor,
        from: egui::Pos2,
        to: egui::Pos2,
        modifiers: egui::Modifiers,
    ) {
        for (position, pressed) in [(from, Some(true)), (to, None), (to, Some(false))] {
            let _ = timeline_pointer_frame(
                ctx,
                scene,
                editor,
                timeline_pointer_events(position, pressed, modifiers),
                modifiers,
                true,
            );
        }
    }

    #[test]
    fn timeline_box_pointer_replace_add_toggle_preserves_hidden_and_exact_sources() {
        let mut scene = timeline_pointer_fixture().unwrap();
        scene
            .execute(Command::SetShapeKeyKeyframe {
                object_id: ObjectId(1),
                shape_key_id: scene.object(ObjectId(1)).unwrap().shape_keys[0].id,
                frame: 80.125,
                weight: 0.25,
                interpolation: Interpolation::Step,
            })
            .unwrap();
        let tracks = rows(&scene, ObjectFilter::All, PropertyFilter::All);
        let hidden = tracks[1]
            .keys
            .iter()
            .find(|key| key.frame() == 80.125)
            .unwrap();
        let mut editor = selected_editor(&scene, &tracks[1], hidden);
        editor.object_filter = ObjectFilter::All;
        let ctx = egui::Context::default();
        let layout = pointer_layout(&ctx, &scene, &mut editor);
        let first = &layout.rows[0];
        let last = &layout.rows[2];
        let anchor = egui::pos2(frame_x(8.0, first.plot, 0.0, 40.0), first.plot.top() + 1.0);
        let corner = egui::pos2(
            frame_x(17.0, last.plot, 0.0, 40.0),
            last.plot.bottom() - 1.0,
        );
        let before = scene.summary().unwrap();
        pointer_sequence(
            &ctx,
            &scene,
            &mut editor,
            anchor,
            corner,
            egui::Modifiers::NONE,
        );
        assert_eq!(
            editor.selection.len(),
            4,
            "three visible key types plus hidden source"
        );
        assert!(editor
            .selection
            .iter()
            .any(|source| source.key.frame() == 80.125));
        assert!(editor
            .selection
            .iter()
            .any(|source| source.key.frame() == 12.5));
        assert!(!editor.dirty());
        let selected = editor.selection.clone();
        pointer_sequence(
            &ctx,
            &scene,
            &mut editor,
            anchor,
            corner,
            egui::Modifiers::SHIFT,
        );
        assert_eq!(editor.selection, selected, "Add is idempotent");
        pointer_sequence(
            &ctx,
            &scene,
            &mut editor,
            anchor,
            corner,
            egui::Modifiers::CTRL,
        );
        assert_eq!(
            editor.selection.len(),
            1,
            "Toggle acts once against the press snapshot"
        );
        assert_eq!(editor.selection[0].key.frame(), 80.125);
        pointer_sequence(
            &ctx,
            &scene,
            &mut editor,
            anchor,
            corner,
            egui::Modifiers::CTRL,
        );
        assert_eq!(editor.selection.len(), 4);
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn timeline_box_then_drag_uses_the_same_pointer_context() {
        let scene = timeline_pointer_fixture().unwrap();
        let mut editor = KeyframeEditor {
            object_filter: ObjectFilter::All,
            ..Default::default()
        };
        let ctx = egui::Context::default();
        let layout = pointer_layout(&ctx, &scene, &mut editor);
        let row = &layout.rows[0];
        let anchor = egui::pos2(frame_x(8.0, row.plot, 0.0, 40.0), row.plot.top() + 1.0);
        let corner = egui::pos2(
            frame_x(22.0, row.plot, 0.0, 40.0),
            layout.rows[2].plot.bottom() - 1.0,
        );
        pointer_sequence(
            &ctx,
            &scene,
            &mut editor,
            anchor,
            corner,
            egui::Modifiers::NONE,
        );
        assert_eq!(editor.selection.len(), 4);
        let from = egui::pos2(frame_x(10.0, row.plot, 0.0, 40.0), row.plot.center().y);
        let to = egui::pos2(frame_x(15.0, row.plot, 0.0, 40.0), row.plot.center().y);
        for (label, position, pressed) in [
            ("press", from, Some(true)),
            ("move", to, None),
            ("release", to, Some(false)),
        ] {
            let actual = timeline_pointer_frame(
                &ctx,
                &scene,
                &mut editor,
                timeline_pointer_events(position, pressed, egui::Modifiers::NONE),
                egui::Modifiers::NONE,
                true,
            );
            assert!(
                editor.timeline.is_some(),
                "{label}: the next pointer gesture was intercepted; error={:?}",
                editor.error
            );
            assert_eq!(actual.viewport, layout.viewport);
        }
        assert!(
            editor.preview_scene(&scene).is_some(),
            "selected={}, session={}, retime={}, error={:?}",
            editor.selection.len(),
            editor.timeline.is_some(),
            editor.retime.is_some(),
            editor.error
        );
    }

    #[test]
    fn timeline_drag_pointer_previews_stages_typed_offset_and_publishes_one_history_step() {
        let mut scene = timeline_pointer_fixture().unwrap();
        let mut editor = all_selected(&scene);
        editor.object_filter = ObjectFilter::All;
        let ctx = egui::Context::default();
        let layout = pointer_layout(&ctx, &scene, &mut editor);
        let row = &layout.rows[0];
        let from = egui::pos2(frame_x(10.0, row.plot, 0.0, 40.0), row.plot.center().y);
        let to = egui::pos2(frame_x(15.0, row.plot, 0.0, 40.0), row.plot.center().y);
        let before = scene.summary().unwrap();
        let settings = scene.animation_settings.clone();
        let count = editor.selection.len();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let _ = timeline_pointer_frame(
            &ctx,
            &scene,
            &mut editor,
            timeline_pointer_events(from, Some(true), egui::Modifiers::NONE),
            egui::Modifiers::NONE,
            true,
        );
        assert!(
            editor.pending_commands(&scene).is_err(),
            "a held press cannot be saved"
        );
        let _ = timeline_pointer_frame(
            &ctx,
            &scene,
            &mut editor,
            timeline_pointer_events(to, None, egui::Modifiers::NONE),
            egui::Modifiers::NONE,
            true,
        );
        assert_eq!(
            editor.selection.len(),
            count,
            "dragging a selected key retains all selected tracks"
        );
        assert!(editor.preview_scene(&scene).is_some());
        assert!(
            editor.pending_commands(&scene).is_err(),
            "Apply waits for release"
        );
        let _ = timeline_pointer_frame(
            &ctx,
            &scene,
            &mut editor,
            timeline_pointer_events(to, Some(false), egui::Modifiers::NONE),
            egui::Modifiers::NONE,
            true,
        );
        assert!(editor.timeline.as_ref().unwrap().gesture.is_none());
        assert!(editor.pending_commands(&scene).is_ok());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        editor.retime.as_mut().unwrap().offset = 3.125;
        assert!(
            editor.preview_scene(&scene).is_none(),
            "numeric editing invalidates old pixels"
        );
        editor.preview_retime(&scene).unwrap();
        let expected = editor
            .retime
            .as_ref()
            .unwrap()
            .destinations(&scene)
            .unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        scene
            .execute_batch_from(
                scene.project_id,
                scene.revision,
                commands,
                false,
                ezee_core::CommandOrigin::new("native", "animation.retime_keys"),
            )
            .unwrap();
        assert_eq!(scene.current_frame, 20.0);
        assert_eq!(scene.animation_settings, settings);
        for source in expected {
            assert_eq!(
                read_key(&scene, &source.track, source.key.frame()),
                Some(source.key)
            );
        }
        let after = scene.digest().unwrap();
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before["digest"]);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), after);
    }

    #[test]
    fn timeline_pointer_cancel_escape_focus_outside_and_scroll_restore_selection() {
        for reason in ["escape", "focus", "outside", "gone", "scroll"] {
            let scene = timeline_pointer_fixture().unwrap();
            let tracks = rows(&scene, ObjectFilter::All, PropertyFilter::All);
            let mut editor = selected_editor(&scene, &tracks[1], &tracks[1].keys[0]);
            editor.object_filter = ObjectFilter::All;
            let initial = editor.selection.clone();
            let ctx = egui::Context::default();
            let layout = pointer_layout(&ctx, &scene, &mut editor);
            let row = &layout.rows[0];
            let from = egui::pos2(frame_x(10.0, row.plot, 0.0, 40.0), row.plot.center().y);
            let to = egui::pos2(frame_x(15.0, row.plot, 0.0, 40.0), row.plot.center().y);
            let before = scene.summary().unwrap();
            for (position, pressed) in [(from, Some(true)), (to, None)] {
                let _ = timeline_pointer_frame(
                    &ctx,
                    &scene,
                    &mut editor,
                    timeline_pointer_events(position, pressed, egui::Modifiers::NONE),
                    egui::Modifiers::NONE,
                    true,
                );
            }
            assert!(editor.preview_scene(&scene).is_some(), "{reason}");
            let events = match reason {
                "escape" => vec![egui::Event::Key {
                    key: egui::Key::Escape,
                    physical_key: Some(egui::Key::Escape),
                    pressed: true,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                }],
                "outside" => vec![egui::Event::PointerMoved(
                    layout.viewport.min - egui::vec2(2.0, 2.0),
                )],
                "gone" => vec![egui::Event::PointerGone],
                "scroll" => vec![egui::Event::MouseWheel {
                    unit: egui::MouseWheelUnit::Point,
                    delta: egui::vec2(0.0, 25.0),
                    modifiers: egui::Modifiers::NONE,
                }],
                _ => vec![],
            };
            let _ = timeline_pointer_frame(
                &ctx,
                &scene,
                &mut editor,
                events,
                egui::Modifiers::NONE,
                reason != "focus",
            );
            assert!(
                !editor.dirty() && editor.preview_scene(&scene).is_none(),
                "{reason}"
            );
            assert_eq!(editor.selection, initial, "{reason}");
            assert_eq!(scene.summary().unwrap(), before, "{reason}");
        }
    }

    #[test]
    fn timeline_box_escape_restores_selection_and_marker_click_remains_exact_scrub() {
        let scene = timeline_pointer_fixture().unwrap();
        let mut editor = all_selected(&scene);
        editor.object_filter = ObjectFilter::All;
        let initial = editor.selection.clone();
        let ctx = egui::Context::default();
        let layout = pointer_layout(&ctx, &scene, &mut editor);
        let row = &layout.rows[0];
        let from = egui::pos2(frame_x(8.0, row.plot, 0.0, 40.0), row.plot.top() + 1.0);
        let to = egui::pos2(
            frame_x(17.0, row.plot, 0.0, 40.0),
            layout.rows[2].plot.bottom() - 1.0,
        );
        for (position, pressed) in [(from, Some(true)), (to, None)] {
            let _ = timeline_pointer_frame(
                &ctx,
                &scene,
                &mut editor,
                timeline_pointer_events(position, pressed, egui::Modifiers::NONE),
                egui::Modifiers::NONE,
                true,
            );
        }
        assert_eq!(editor.selection.len(), 3);
        let _ = timeline_pointer_frame(
            &ctx,
            &scene,
            &mut editor,
            vec![egui::Event::Key {
                key: egui::Key::Escape,
                physical_key: Some(egui::Key::Escape),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
            egui::Modifiers::NONE,
            true,
        );
        assert_eq!(editor.selection, initial);
        let _ = timeline_pointer_frame(
            &ctx,
            &scene,
            &mut editor,
            timeline_pointer_events(to, Some(false), egui::Modifiers::NONE),
            egui::Modifiers::NONE,
            true,
        );
        let shape = &layout.rows[1];
        let exact = egui::pos2(frame_x(12.5, shape.plot, 0.0, 40.0), shape.plot.center().y);
        let _ = timeline_pointer_frame(
            &ctx,
            &scene,
            &mut editor,
            timeline_pointer_events(exact, Some(true), egui::Modifiers::NONE),
            egui::Modifiers::NONE,
            true,
        );
        let result = timeline_pointer_frame(
            &ctx,
            &scene,
            &mut editor,
            timeline_pointer_events(exact, Some(false), egui::Modifiers::NONE),
            egui::Modifiers::NONE,
            true,
        );
        assert_eq!(result.scrub, Some(12.5));
        assert!(!editor.dirty());
    }

    #[test]
    fn timeline_drag_stale_revision_frame_project_and_collision_never_publish() {
        for reason in ["revision", "frame", "project", "collision"] {
            let mut scene = timeline_pointer_fixture().unwrap();
            let tracks = rows(&scene, ObjectFilter::All, PropertyFilter::All);
            let mut editor = selected_editor(&scene, &tracks[0], &tracks[0].keys[0]);
            editor.object_filter = ObjectFilter::All;
            let ctx = egui::Context::default();
            let layout = pointer_layout(&ctx, &scene, &mut editor);
            let row = &layout.rows[0];
            let from = egui::pos2(frame_x(10.0, row.plot, 0.0, 40.0), row.plot.center().y);
            let target = if reason == "collision" { 20.0 } else { 15.0 };
            let to = egui::pos2(frame_x(target, row.plot, 0.0, 40.0), row.plot.center().y);
            pointer_sequence(&ctx, &scene, &mut editor, from, to, egui::Modifiers::NONE);
            let before = scene.summary().unwrap();
            if reason == "collision" {
                assert!(editor.pending_commands(&scene).is_err());
                assert!(editor.preview_scene(&scene).is_none());
                assert!(editor.error.as_ref().unwrap().contains("unselected"));
                assert_eq!(scene.summary().unwrap(), before);
                continue;
            }
            assert!(editor.preview_scene(&scene).is_some());
            match reason {
                "revision" => {
                    scene
                        .execute(Command::Rename {
                            object_id: ObjectId(1),
                            name: "Changed".into(),
                        })
                        .unwrap();
                }
                "frame" => scene.current_frame = 21.0,
                "project" => scene.project_id = uuid::Uuid::new_v4(),
                _ => unreachable!(),
            }
            assert!(editor.pending_commands(&scene).is_err());
            assert!(editor.preview_scene(&scene).is_none());
            let changed = scene.summary().unwrap();
            let _ = timeline_pointer_frame(
                &ctx,
                &scene,
                &mut editor,
                vec![],
                egui::Modifiers::NONE,
                true,
            );
            assert!(!editor.dirty());
            assert_eq!(scene.summary().unwrap(), changed);
        }
    }

    #[test]
    fn timeline_pointer_navigation_text_and_disabled_tracks_do_not_start_gestures() {
        let scene = timeline_pointer_fixture().unwrap();
        let mut editor = all_selected(&scene);
        editor.object_filter = ObjectFilter::All;
        let initial = editor.selection.clone();
        let ctx = egui::Context::default();
        let layout = pointer_layout(&ctx, &scene, &mut editor);
        let row = &layout.rows[0];
        let from = egui::pos2(frame_x(10.0, row.plot, 0.0, 40.0), row.plot.center().y);
        pointer_sequence(
            &ctx,
            &scene,
            &mut editor,
            from,
            from + egui::vec2(50.0, 0.0),
            egui::Modifiers::ALT,
        );
        assert!(!editor.dirty());
        assert_eq!(editor.selection, initial);
        for button in [egui::PointerButton::Secondary, egui::PointerButton::Middle] {
            for pressed in [true, false] {
                let _ = timeline_pointer_frame(
                    &ctx,
                    &scene,
                    &mut editor,
                    vec![
                        egui::Event::PointerMoved(from),
                        egui::Event::PointerButton {
                            pos: from,
                            button,
                            pressed,
                            modifiers: egui::Modifiers::NONE,
                        },
                    ],
                    egui::Modifiers::NONE,
                    true,
                );
            }
        }
        assert!(!editor.dirty());
        assert_eq!(editor.selection, initial);
        assert_eq!(scene.current_frame, 20.0);
    }

    fn duplicate_fixture() -> Scene {
        let mut scene = scene_with_keys();
        scene
            .execute(Command::AddBevel {
                object_id: ObjectId(1),
                name: "Animated bevel".into(),
                width: 0.1,
                segments: 1,
                profile: 0.5,
                edge_mask: vec![],
                vertex_mask: vec![],
            })
            .unwrap();
        let modifier_id = scene.object(ObjectId(1)).unwrap().modifiers[0].id();
        scene
            .execute(Command::CreateMaterial {
                material: ezee_core::Material {
                    name: "Animated paint".into(),
                    ..Default::default()
                },
            })
            .unwrap();
        let values = [
            (
                PropertyTarget::Modifier {
                    object_id: ObjectId(1),
                    modifier_id,
                    property: ezee_core::ModifierProperty::BevelWidth,
                },
                ezee_core::PropertyValue::Scalar(0.15),
                Interpolation::Linear,
            ),
            (
                PropertyTarget::Modifier {
                    object_id: ObjectId(1),
                    modifier_id,
                    property: ezee_core::ModifierProperty::BevelSegments,
                },
                ezee_core::PropertyValue::Scalar(2.0),
                Interpolation::Step,
            ),
            (
                PropertyTarget::Modifier {
                    object_id: ObjectId(1),
                    modifier_id,
                    property: ezee_core::ModifierProperty::BevelClampOverlap,
                },
                ezee_core::PropertyValue::Boolean(true),
                Interpolation::Step,
            ),
            (
                PropertyTarget::Material {
                    material: "Animated paint".into(),
                    property: ezee_core::MaterialProperty::BaseColor,
                },
                ezee_core::PropertyValue::Vector3([0.12, 0.24, 0.36]),
                Interpolation::Linear,
            ),
            (
                PropertyTarget::Material {
                    material: "Animated paint".into(),
                    property: ezee_core::MaterialProperty::Roughness,
                },
                ezee_core::PropertyValue::Scalar(0.42),
                Interpolation::Step,
            ),
        ];
        for (target, value, interpolation) in values {
            scene
                .execute(Command::SetPropertyKeyframe {
                    target,
                    keyframe: PropertyKeyframe {
                        frame: 5.0,
                        value,
                        interpolation,
                    },
                })
                .unwrap();
        }
        scene
    }

    fn selected_editor(scene: &Scene, row: &TrackRow, key: &KeyValue) -> KeyframeEditor {
        let mut editor = KeyframeEditor::default();
        editor.select(scene, row.track.clone(), key.clone());
        editor
    }

    fn all_selected(scene: &Scene) -> KeyframeEditor {
        let mut editor = KeyframeEditor::default();
        for row in rows(scene, ObjectFilter::All, PropertyFilter::All) {
            for key in row.keys {
                editor
                    .change_selection(scene, row.track.clone(), key, SelectionMode::Add)
                    .unwrap();
            }
        }
        editor
    }

    fn native_close_keys() -> Scene {
        let fixture = scene_with_keys();
        let mut value = serde_json::to_value(&fixture).unwrap();
        let object = &mut value["contents"]["objects"]["1"];
        let mut transform_a = object["transform_keyframes"][0].clone();
        let mut transform_b = object["transform_keyframes"][1].clone();
        transform_a["frame"] = serde_json::json!(0.0);
        transform_b["frame"] = serde_json::json!(0.000005);
        object["transform_keyframes"] = serde_json::json!([transform_a, transform_b]);
        let mut shape_a = object["shape_keys"][0]["keyframes"][0].clone();
        let mut shape_b = shape_a.clone();
        shape_a["frame"] = serde_json::json!(0.0);
        shape_a["weight"] = serde_json::json!(0.25);
        shape_b["frame"] = serde_json::json!(0.000005);
        shape_b["weight"] = serde_json::json!(0.75);
        object["shape_keys"][0]["keyframes"] = serde_json::json!([shape_a, shape_b]);
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("exact-close-keys.ezee");
        std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
        Scene::open(path).unwrap()
    }

    #[test]
    fn time_scale_all_typed_tracks_preserve_snapshots_preview_save_history_and_replay() {
        let fixture = duplicate_fixture();
        let dir = tempfile::tempdir().unwrap();
        for (case, pivot, scale) in [
            ("expand", 0.0, 2.0),
            ("compress", 5.0, 0.5),
            ("reverse", 10.0, -1.0),
        ] {
            let mut scene = fixture.clone();
            let mut editor = all_selected(&scene);
            editor.start_scale(&scene, pivot, scale).unwrap();
            let before = scene.summary().unwrap();
            let before_frame = scene.current_frame;
            let before_settings = scene.animation_settings.clone();
            let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
            let sources = editor.selection.clone();
            let destinations = editor
                .retime
                .as_ref()
                .unwrap()
                .destinations(&scene)
                .unwrap();
            assert_eq!(sources.len(), 8);
            for (source, destination) in sources.iter().zip(&destinations) {
                let mut expected = source.key.clone();
                *expected.frame_mut() =
                    (pivot + (f64::from(source.key.frame()) - pivot) * scale) as f32;
                assert_eq!(
                    destination.key, expected,
                    "time scale preserves every typed value and interpolation"
                );
            }
            let commands = editor.pending_commands(&scene).unwrap();
            assert!(
                commands.len() < sources.len() * 2,
                "stationary pivot keys need no Remove or Set"
            );
            editor.preview_retime(&scene).unwrap();
            for destination in &destinations {
                assert_eq!(
                    read_key(
                        editor.preview_scene(&scene).unwrap(),
                        &destination.track,
                        destination.key.frame()
                    ),
                    Some(destination.key.clone())
                );
            }
            assert_eq!(scene.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                journal
            );
            editor.cancel();
            assert!(!editor.dirty() && editor.preview_scene(&scene).is_none());
            editor = all_selected(&scene);
            editor.start_scale(&scene, pivot, scale).unwrap();
            scene
                .execute_batch(
                    scene.project_id,
                    scene.revision,
                    editor.pending_commands(&scene).unwrap(),
                    false,
                )
                .unwrap();
            let after = scene.digest().unwrap();
            assert_eq!(scene.current_frame, before_frame);
            assert_eq!(scene.animation_settings, before_settings);
            assert_eq!(
                rows(&scene, ObjectFilter::All, PropertyFilter::All)
                    .iter()
                    .map(|row| row.keys.len())
                    .sum::<usize>(),
                sources.len()
            );
            scene.undo().unwrap();
            assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
            assert!(scene.can_redo());
            editor.preview_retime(&scene).unwrap();
            let commands = editor.pending_commands(&scene).unwrap();
            assert!(crate::session::save_document(
                &mut scene,
                commands,
                &dir.path().join("missing/time-scale.ezee")
            )
            .is_err());
            assert!(editor.dirty() && scene.can_redo());
            assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
            let path = dir.path().join(format!("time-scale-{case}.ezee"));
            let commands = editor.pending_commands(&scene).unwrap();
            crate::session::save_document(&mut scene, commands, &path).unwrap();
            assert_eq!(scene.digest().unwrap(), after);
            assert_eq!(Scene::open(path).unwrap().digest().unwrap(), after);
            for destination in &destinations {
                assert_eq!(
                    read_key(&scene, &destination.track, destination.key.frame()),
                    Some(destination.key.clone())
                );
            }
            scene.undo().unwrap();
            assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
            scene.redo().unwrap();
            assert_eq!(scene.digest().unwrap(), after);
            let log = scene.command_log_file().unwrap();
            let base = dir.path().join(format!("scale-{case}-base.ezee"));
            std::fs::write(&base, serde_json::to_vec(&log.base).unwrap()).unwrap();
            let mut replay = Scene::open(base).unwrap();
            replay.replay_command_log(&log, false).unwrap();
            assert_eq!(replay.digest().unwrap(), after);
        }
    }

    #[test]
    fn time_scale_rejects_invalid_pivot_scale_bounds_noops_and_f32_collapse() {
        let fixture = scene_with_keys();
        let before = fixture.summary().unwrap();
        for (pivot, scale) in [
            (f64::NAN, 2.0),
            (f64::INFINITY, 2.0),
            (f64::NEG_INFINITY, -1.0),
            (0.0, f64::NAN),
            (0.0, f64::INFINITY),
            (0.0, f64::NEG_INFINITY),
            (0.0, 0.0),
            (0.0, -0.0),
            (0.0, -1.0),
            (0.0, 1_000_001.0),
            (0.0, f64::MAX),
            (f64::MAX, -f64::MAX),
            (5.0, 1.0),
            (f64::MAX, 1.0),
            (0.0, 1.0 + 1e-12),
            (5.0, 1e-20),
        ] {
            let mut editor = all_selected(&fixture);
            editor.start_scale(&fixture, pivot, scale).unwrap();
            assert!(editor.dirty());
            assert!(
                editor.pending_commands(&fixture).is_err(),
                "invalid pivot {pivot}, scale {scale}"
            );
            assert!(editor.preview_retime(&fixture).is_err());
            assert!(editor.preview_scene(&fixture).is_none());
            assert_eq!(fixture.summary().unwrap(), before);
        }
        // A pivot-only selection is a no-op for every scale, including reversal.
        let row = rows(&fixture, ObjectFilter::All, PropertyFilter::ShapeKeys).remove(0);
        for scale in [0.5, 1.0, 2.0, -1.0, f64::MAX] {
            let mut editor = selected_editor(&fixture, &row, &row.keys[0]);
            editor.start_scale(&fixture, 5.0, scale).unwrap();
            assert!(editor
                .pending_commands(&fixture)
                .unwrap_err()
                .to_string()
                .contains("no-op"));
        }
        for (pivot, scale, expected) in [
            (0.0, 1e-10, 0.0000000005_f64 as f32),
            (1e20, 1.0 - f64::EPSILON, 22_209.460_492_503_13_f64 as f32),
        ] {
            let mut editor = selected_editor(&fixture, &row, &row.keys[0]);
            editor.start_scale(&fixture, pivot, scale).unwrap();
            let destination = editor
                .retime
                .as_ref()
                .unwrap()
                .destinations(&fixture)
                .unwrap();
            assert_eq!(
                destination[0].key.frame(),
                expected,
                "f64 scale/pivot math must retain precision near zero scale and distant pivots"
            );
        }
        let transform = rows(&fixture, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        for destination in [0.0, 1_000_000.0] {
            let mut editor = selected_editor(&fixture, &transform, &transform.keys[1]);
            editor
                .start_scale(&fixture, 5.0, (destination - 5.0) / 5.0)
                .unwrap();
            if destination == 0.0 {
                assert!(
                    editor.pending_commands(&fixture).is_err(),
                    "unselected frame-zero key blocks reversal"
                );
            } else {
                editor.preview_retime(&fixture).unwrap();
                assert_eq!(
                    editor.preview_scene(&fixture).unwrap().current_frame,
                    destination as f32
                );
                assert_eq!(fixture.animation_settings.frame_end, 120.0);
            }
        }
        // Reversing identical same-track snapshots produces the exact same scene.
        let mut value = serde_json::to_value(&fixture).unwrap();
        let mut copy = value["contents"]["objects"]["1"]["transform_keyframes"][0].clone();
        copy["frame"] = serde_json::json!(10.0);
        value["contents"]["objects"]["1"]["transform_keyframes"][1] = copy;
        let identical: Scene = serde_json::from_value(value).unwrap();
        identical.validate().unwrap();
        let mut editor = KeyframeEditor::default();
        for key in rows(&identical, ObjectFilter::All, PropertyFilter::Transform)
            .remove(0)
            .keys
        {
            editor
                .change_selection(&identical, transform.track.clone(), key, SelectionMode::Add)
                .unwrap();
        }
        editor.start_scale(&identical, 5.0, -1.0).unwrap();
        assert!(editor
            .pending_commands(&identical)
            .unwrap_err()
            .to_string()
            .contains("no-op"));
    }

    #[test]
    fn time_scale_negative_swaps_selected_sources_but_preserves_unselected_tracks_and_keys() {
        let fixture = duplicate_fixture();
        let transform = rows(&fixture, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        let mut editor = KeyframeEditor::default();
        for key in transform.keys.iter().rev() {
            editor
                .change_selection(
                    &fixture,
                    transform.track.clone(),
                    key.clone(),
                    SelectionMode::Add,
                )
                .unwrap();
        }
        editor.start_scale(&fixture, 5.0, -1.0).unwrap();
        let commands = editor.pending_commands(&fixture).unwrap();
        assert_eq!(commands.len(), 4);
        assert!(commands[..2]
            .iter()
            .all(|command| matches!(command, Command::RemoveTransformKeyframe { .. })));
        let mut scene = fixture.clone();
        scene
            .execute_batch(scene.project_id, scene.revision, commands, false)
            .unwrap();
        for (source, frame) in transform.keys.iter().zip([10.0, 0.0]) {
            let mut expected = source.clone();
            *expected.frame_mut() = frame;
            assert_eq!(read_key(&scene, &transform.track, frame), Some(expected));
        }
        for row in rows(&fixture, ObjectFilter::All, PropertyFilter::All)
            .into_iter()
            .filter(|row| row.track != transform.track)
        {
            for key in row.keys {
                assert_eq!(read_key(&scene, &row.track, key.frame()), Some(key));
            }
        }
        let mut editor = selected_editor(&fixture, &transform, &transform.keys[1]);
        editor.start_scale(&fixture, 5.0, -1.0).unwrap();
        assert!(editor
            .pending_commands(&fixture)
            .unwrap_err()
            .to_string()
            .contains("unselected"));
        assert_eq!(
            fixture
                .object(ObjectId(1))
                .unwrap()
                .transform_keyframes
                .len(),
            2
        );
    }

    #[test]
    fn time_scale_stationary_pivot_and_close_selected_sources_keep_removal_footprints_safe() {
        let close = native_close_keys();
        let row = rows(&close, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        let mut editor = selected_editor(&close, &row, &row.keys[1]);
        editor.start_scale(&close, 0.0, 10.0).unwrap();
        assert!(editor
            .pending_commands(&close)
            .unwrap_err()
            .to_string()
            .contains("removal tolerance"));
        for property in [PropertyFilter::Transform, PropertyFilter::ShapeKeys] {
            let row = rows(&close, ObjectFilter::All, property).remove(0);
            let mut editor = KeyframeEditor::default();
            for key in row.keys.iter().rev() {
                editor
                    .change_selection(&close, row.track.clone(), key.clone(), SelectionMode::Add)
                    .unwrap();
            }
            editor.start_scale(&close, 0.0, 10.0).unwrap();
            let destinations = editor
                .retime
                .as_ref()
                .unwrap()
                .destinations(&close)
                .unwrap();
            let commands = editor.pending_commands(&close).unwrap();
            assert_eq!(
                commands.len(),
                3,
                "moving close source consumes and restores the stationary pivot snapshot"
            );
            let mut scene = close.clone();
            scene
                .execute_batch(scene.project_id, scene.revision, commands, false)
                .unwrap();
            for destination in destinations {
                assert_eq!(
                    read_key(&scene, &destination.track, destination.key.frame()),
                    Some(destination.key)
                );
            }
            scene.undo().unwrap();
            assert_eq!(scene.digest().unwrap(), close.digest().unwrap());
        }
        // A pivot key beside an unselected close neighbor remains untouched.
        // Another selected track moves, so the whole selection is not a no-op.
        let transform = rows(&close, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        let shape = rows(&close, ObjectFilter::All, PropertyFilter::ShapeKeys).remove(0);
        let mut fixture = close.clone();
        let mut moving = shape.keys[0].clone();
        *moving.frame_mut() = 10.0;
        fixture
            .execute(set_key_command(&shape.track, &moving))
            .unwrap();
        let before = fixture.digest().unwrap();
        let mut editor = selected_editor(&fixture, &transform, &transform.keys[0]);
        editor
            .change_selection(&fixture, shape.track.clone(), moving, SelectionMode::Add)
            .unwrap();
        editor.start_scale(&fixture, 0.0, 2.0).unwrap();
        let commands = editor.pending_commands(&fixture).unwrap();
        assert_eq!(
            commands.len(),
            2,
            "stationary source generates no tolerance-based mutations"
        );
        fixture
            .execute_batch(fixture.project_id, fixture.revision, commands, false)
            .unwrap();
        for key in &transform.keys {
            assert_eq!(
                read_key(&fixture, &transform.track, key.frame()),
                Some(key.clone())
            );
        }
        fixture.undo().unwrap();
        assert_eq!(fixture.digest().unwrap(), before);
    }

    #[test]
    fn time_scale_preview_guards_track_mode_pivot_scale_source_and_agent_state() {
        let fixture = duplicate_fixture();
        let mut editor = all_selected(&fixture);
        editor.start_scale(&fixture, 5.0, -1.0).unwrap();
        editor.retime.as_mut().unwrap().offset = f64::NAN;
        editor.preview_retime(&fixture).unwrap();
        assert!(
            editor.preview_scene(&fixture).is_some(),
            "invalid inactive offset does not poison a valid scale preview"
        );
        editor.retime.as_mut().unwrap().pivot = 5.25;
        assert!(editor.preview_scene(&fixture).is_none());
        editor.preview_retime(&fixture).unwrap();
        editor.retime.as_mut().unwrap().scale = -0.5;
        assert!(editor.preview_scene(&fixture).is_none());
        editor.preview_retime(&fixture).unwrap();
        editor.retime.as_mut().unwrap().mode = RetimeMode::Offset;
        assert!(editor.preview_scene(&fixture).is_none());
        editor.retime.as_mut().unwrap().offset = 1.0;
        editor.retime.as_mut().unwrap().scale = f64::NAN;
        editor.preview_retime(&fixture).unwrap();
        assert!(
            editor.preview_scene(&fixture).is_some(),
            "invalid inactive scale does not poison a valid offset preview"
        );
        editor.retime.as_mut().unwrap().scale = -0.5;
        editor.retime.as_mut().unwrap().mode = RetimeMode::Scale;
        assert!(editor.preview_scene(&fixture).is_none());
        editor.preview_retime(&fixture).unwrap();
        let mut foreign = fixture.clone();
        foreign.project_id = uuid::Uuid::new_v4();
        assert!(editor.pending_commands(&foreign).is_err());
        assert!(editor.preview_scene(&foreign).is_none());
        for source in &editor.selection {
            let mut changed = fixture.clone();
            changed
                .execute(source.draft(source.key.clone()).remove_command())
                .unwrap();
            assert!(editor.pending_commands(&changed).is_err());
            assert!(editor.preview_scene(&changed).is_none());
        }
        let mut scene = fixture.clone();
        let before = scene.summary().unwrap();
        let state = crate::EditorState {
            dirty: true,
            pending_drafts: editor.dirty(),
            pending_document_action: false,
            active_render_jobs: 0,
        };
        let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
            "project_id":scene.project_id,"expected_revision":scene.revision,"commands":[{"command":"scene.rename","args":{"object_id":1,"name":"Blocked"}}]
        }}).to_string();
        let response: serde_json::Value =
            serde_json::from_str(&crate::agent_bridge::dispatch(&mut scene, &request, &state))
                .unwrap();
        assert_eq!(response["error"]["data"]["code"], "ui_busy");
        assert_eq!(scene.summary().unwrap(), before);
        editor.cancel();
        assert!(!editor.dirty() && editor.preview_scene(&scene).is_none());
    }

    #[test]
    fn time_scale_mode_pivot_factor_and_actions_are_named_keyboard_controls() {
        fn key(key: egui::Key) -> egui::Event {
            egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }
        }
        fn focus(output: &egui::FullOutput) -> Option<&str> {
            let tree = output.platform_output.accesskit_update.as_ref()?;
            tree.nodes
                .iter()
                .find(|(id, _)| *id == tree.focus)
                .and_then(|(_, node)| node.label())
        }
        fn draw(
            ctx: &egui::Context,
            draft: &mut RetimeDraft,
            events: Vec<egui::Event>,
        ) -> (egui::FullOutput, DuplicateActions) {
            let mut actions = DuplicateActions::default();
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 400.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let start = ui.next_widget_position();
                        actions = retime_controls(ui, draft);
                        let rect = egui::Rect::from_min_max(
                            start,
                            egui::pos2(ui.max_rect().right(), ui.next_widget_position().y),
                        );
                        ctx.data_mut(|data| data.insert_temp(keyframe_focus_rect_id(), rect));
                    });
                },
            );
            (output, actions)
        }
        let scene = duplicate_fixture();
        let mut editor = all_selected(&scene);
        editor.start_retime(&scene, 1.0).unwrap();
        let mut draft = editor.retime.unwrap();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let _ = draw(&ctx, &mut draft, vec![]);
        let mut switched = false;
        for _ in 0..16 {
            let _ = draw(&ctx, &mut draft, vec![key(egui::Key::Tab)]);
            let (output, _) = draw(&ctx, &mut draft, vec![]);
            if focus(&output) == Some("Retime mode Scale around pivot") {
                let _ = draw(&ctx, &mut draft, vec![key(egui::Key::Enter)]);
                switched = true;
                break;
            }
        }
        assert!(
            switched && draft.mode == RetimeMode::Scale,
            "keyboard activates the explicit time scale mode"
        );
        let labels = [
            "Selected keys time scale pivot",
            "Selected keys time scale factor",
            "Preview selected key retime",
            "Apply selected key retime",
            "Cancel selected key retime",
        ];
        let (output, _) = draw(&ctx, &mut draft, vec![]);
        let tree = output.platform_output.accesskit_update.unwrap();
        for label in labels {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(label)),
                "missing named time-scale control {label}"
            );
        }
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..24 {
            let _ = draw(&ctx, &mut draft, vec![key(egui::Key::Tab)]);
            let (output, _) = draw(&ctx, &mut draft, vec![]);
            if let Some(label) = focus(&output).filter(|label| labels.contains(label)) {
                seen.insert(label.to_owned());
                assert!(keyframe_owns_keyboard_focus(&ctx));
                if label == labels[0] || label == labels[1] {
                    let before = if label == labels[0] {
                        draft.pivot
                    } else {
                        draft.scale
                    };
                    let _ = draw(&ctx, &mut draft, vec![key(egui::Key::ArrowUp)]);
                    assert!(if label == labels[0] {
                        draft.pivot > before
                    } else {
                        draft.scale > before
                    });
                } else {
                    let (_, actions) = draw(&ctx, &mut draft, vec![key(egui::Key::Enter)]);
                    assert!(match label {
                        "Preview selected key retime" => actions.preview,
                        "Apply selected key retime" => actions.apply,
                        _ => actions.cancel,
                    });
                }
            }
        }
        for label in labels {
            assert!(seen.contains(label), "Tab did not reach {label}: {seen:?}");
        }
    }

    #[test]
    fn native_close_transform_and_shape_keys_keep_exact_selection_and_reject_unsafe_single_edits() {
        let scene = native_close_keys();
        let before = scene.summary().unwrap();
        for row in rows(&scene, ObjectFilter::All, PropertyFilter::All) {
            assert_eq!(row.keys.len(), 2);
            assert!((row.keys[1].frame() - row.keys[0].frame()).abs() < KEY_EPSILON);
            for key in &row.keys {
                assert_eq!(
                    read_key(&scene, &row.track, key.frame()),
                    Some(key.clone()),
                    "exact lookup must not return the earlier neighbor"
                );
                let mut editor = selected_editor(&scene, &row, key);
                let draft = editor.selected.as_ref().unwrap();
                assert!(draft.check_source(&scene).is_ok());
                assert!(
                    draft.delete_commands(&scene).is_err(),
                    "tolerance removal must preserve an unselected neighbor"
                );
                *editor.selected.as_mut().unwrap().edited.frame_mut() = 1.0;
                assert!(
                    editor.pending_commands(&scene).is_err(),
                    "single retime must protect its removal footprint"
                );
                editor.select(&scene, row.track.clone(), key.clone());
                editor.selected.as_mut().unwrap().edited.set_interpolation(
                    if key.interpolation() == Interpolation::Step {
                        Interpolation::Linear
                    } else {
                        Interpolation::Step
                    },
                );
                assert!(
                    editor.pending_commands(&scene).is_err(),
                    "value/interpolation Set must not replace the earlier nearby key"
                );
                // Copying a precise source to a genuinely empty frame is safe:
                // duplication does not remove or replace either source key.
                editor.select(&scene, row.track.clone(), key.clone());
                editor.start_duplicate(&scene, 2.0).unwrap();
                let mut duplicate = scene.clone();
                duplicate
                    .execute_batch(
                        duplicate.project_id,
                        duplicate.revision,
                        editor.pending_commands(&duplicate).unwrap(),
                        false,
                    )
                    .unwrap();
                for original in &row.keys {
                    assert_eq!(
                        read_key(&duplicate, &row.track, original.frame()),
                        Some(original.clone())
                    );
                }
                let mut copied = key.clone();
                *copied.frame_mut() = 2.0;
                assert_eq!(read_key(&duplicate, &row.track, 2.0), Some(copied));
            }
        }
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn multi_retime_close_native_sources_never_remove_unselected_neighbors() {
        let scene = native_close_keys();
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        for row in rows(&scene, ObjectFilter::All, PropertyFilter::All) {
            for key in &row.keys {
                let mut editor = selected_editor(&scene, &row, key);
                editor.start_retime(&scene, 1.0).unwrap();
                assert!(editor
                    .pending_commands(&scene)
                    .unwrap_err()
                    .to_string()
                    .contains("removal tolerance"));
                assert!(editor.preview_retime(&scene).is_err());
                assert!(editor.preview_scene(&scene).is_none());
                editor.reconcile(&scene);
                assert!(
                    editor.dirty(),
                    "valid exact sources are retained for correcting the selection/offset"
                );
                assert_eq!(scene.summary().unwrap(), before);
            }
            let mut editor = KeyframeEditor::default();
            for key in &row.keys {
                editor
                    .change_selection(&scene, row.track.clone(), key.clone(), SelectionMode::Add)
                    .unwrap();
            }
            assert_eq!(
                editor.selection.len(),
                2,
                "nearby exact frames remain distinct selected identities"
            );
            editor.start_retime(&scene, 1.0).unwrap();
            assert!(editor
                .pending_commands(&scene)
                .unwrap_err()
                .to_string()
                .contains("collapse"));
            assert!(editor.preview_retime(&scene).is_err());
            assert_eq!(scene.summary().unwrap(), before);
        }
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        // These two exact sources straddle a destination f32 rounding boundary.
        // Their safe destination gap is > tolerance despite the source gap being
        // <= tolerance. The single removal consumes both; both snapshots return.
        let mut value = serde_json::to_value(&scene).unwrap();
        for key in value["contents"]["objects"]["1"]["transform_keyframes"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
            .skip(1)
        {
            key["frame"] = serde_json::json!(0.000009);
        }
        let expanded: Scene = serde_json::from_value(value).unwrap();
        expanded.validate().unwrap();
        let row = rows(&expanded, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        let mut editor = KeyframeEditor::default();
        for key in row.keys.iter().rev() {
            editor
                .change_selection(
                    &expanded,
                    row.track.clone(),
                    key.clone(),
                    SelectionMode::Add,
                )
                .unwrap();
        }
        editor.start_retime(&expanded, 128.000001).unwrap();
        let destinations = editor
            .retime
            .as_ref()
            .unwrap()
            .destinations(&expanded)
            .unwrap();
        let commands = editor.pending_commands(&expanded).unwrap();
        assert_eq!(
            commands.len(),
            3,
            "one tolerance removal then two precise insertions"
        );
        let mut moved = expanded.clone();
        moved
            .execute_batch(moved.project_id, moved.revision, commands, false)
            .unwrap();
        assert_eq!(
            rows(&moved, ObjectFilter::All, PropertyFilter::Transform)[0]
                .keys
                .len(),
            2
        );
        for destination in destinations {
            assert_eq!(
                read_key(&moved, &destination.track, destination.key.frame()),
                Some(destination.key)
            );
        }
        moved.undo().unwrap();
        assert_eq!(moved.digest().unwrap(), expanded.digest().unwrap());
    }

    #[test]
    fn native_property_tracks_reject_close_keys_and_tolerance_collisions_remain_guarded() {
        let fixture = duplicate_fixture();
        for row in rows(&fixture, ObjectFilter::All, PropertyFilter::All)
            .into_iter()
            .filter(|row| matches!(row.track.property, Property::Keyed(_)))
        {
            let mut value = serde_json::to_value(&fixture).unwrap();
            let (tracks, property) = match &row.track.property {
                Property::Keyed(PropertyTarget::Modifier { property, .. }) => (
                    &mut value["contents"]["objects"]["1"]["modifier_property_tracks"],
                    serde_json::to_value(property).unwrap(),
                ),
                Property::Keyed(PropertyTarget::Material { property, .. }) => (
                    &mut value["contents"]["material_property_tracks"],
                    serde_json::to_value(property).unwrap(),
                ),
                _ => unreachable!(),
            };
            let track = tracks
                .as_array_mut()
                .unwrap()
                .iter_mut()
                .find(|track| track["property"] == property)
                .unwrap();
            let mut near = track["keyframes"][0].clone();
            near["frame"] = serde_json::json!(5.000005);
            track["keyframes"].as_array_mut().unwrap().push(near);
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("invalid-close-property.ezee");
            std::fs::write(&path, serde_json::to_vec(&value).unwrap()).unwrap();
            assert!(
                Scene::open(path).is_err(),
                "native property keys enforce a >tolerance gap"
            );
            let mut editor = selected_editor(&fixture, &row, &row.keys[0]);
            editor
                .start_duplicate(&fixture, row.keys[0].frame() + KEY_EPSILON * 0.5)
                .unwrap();
            assert!(
                editor.pending_commands(&fixture).is_err(),
                "exact source lookup must retain tolerance-based destination occupancy checks"
            );
        }
    }

    #[test]
    fn multi_retime_all_key_types_preview_cancel_apply_save_history_and_replay() {
        let mut scene = duplicate_fixture();
        let mut editor = all_selected(&scene);
        let source_count = editor.selection.len();
        assert_eq!(
            source_count, 8,
            "transform, shape, scalar, RGB, integer and boolean fixture"
        );
        assert!(!editor.dirty());
        let before = scene.summary().unwrap();
        let before_frame = scene.current_frame;
        let before_settings = scene.animation_settings.clone();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        editor.start_retime(&scene, 10.0).unwrap();
        let expected = editor
            .retime
            .as_ref()
            .unwrap()
            .destinations(&scene)
            .unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert_eq!(commands.len(), source_count * 2);
        assert!(commands[..source_count].iter().all(|command| matches!(
            command,
            Command::RemoveTransformKeyframe { .. }
                | Command::RemoveShapeKeyKeyframe { .. }
                | Command::RemovePropertyKeyframe { .. }
        )));
        editor.preview_retime(&scene).unwrap();
        let preview = editor.preview_scene(&scene).unwrap();
        assert_eq!(preview.current_frame, expected[0].key.frame());
        for destination in &expected {
            assert_eq!(
                read_key(preview, &destination.track, destination.key.frame()),
                Some(destination.key.clone())
            );
        }
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        editor.cancel();
        assert!(
            !editor.dirty()
                && editor.preview_scene(&scene).is_none()
                && editor.selection.is_empty()
        );
        assert_eq!(scene.summary().unwrap(), before);
        editor = all_selected(&scene);
        editor.start_retime(&scene, 10.0).unwrap();
        scene
            .execute_batch(
                scene.project_id,
                scene.revision,
                editor.pending_commands(&scene).unwrap(),
                false,
            )
            .unwrap();
        let after = scene.digest().unwrap();
        assert_eq!(scene.current_frame, before_frame);
        assert_eq!(scene.animation_settings, before_settings);
        assert_eq!(
            rows(&scene, ObjectFilter::All, PropertyFilter::All)
                .iter()
                .map(|row| row.keys.len())
                .sum::<usize>(),
            source_count
        );
        for destination in &expected {
            assert_eq!(
                read_key(&scene, &destination.track, destination.key.frame()),
                Some(destination.key.clone())
            );
        }
        scene.undo().unwrap();
        assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
        assert!(scene.can_redo());
        editor.preview_retime(&scene).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let preview_before = editor.preview_scene(&scene).unwrap().digest().unwrap();
        let commands = editor.pending_commands(&scene).unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            commands,
            &dir.path().join("missing/retime.ezee")
        )
        .is_err());
        assert!(scene.can_redo() && editor.dirty());
        assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
        assert_eq!(
            editor.preview_scene(&scene).unwrap().digest().unwrap(),
            preview_before
        );
        let path = dir.path().join("retime.ezee");
        let commands = editor.pending_commands(&scene).unwrap();
        crate::session::save_document(&mut scene, commands, &path).unwrap();
        assert_eq!(scene.digest().unwrap(), after);
        assert_eq!(Scene::open(path).unwrap().digest().unwrap(), after);
        scene.undo().unwrap();
        assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), after);
        let log = scene.command_log_file().unwrap();
        let base = dir.path().join("retime-base.ezee");
        std::fs::write(&base, serde_json::to_vec(&log.base).unwrap()).unwrap();
        let mut replay = Scene::open(base).unwrap();
        replay.replay_command_log(&log, false).unwrap();
        assert_eq!(replay.digest().unwrap(), after);
    }

    #[test]
    fn multi_retime_collision_checks_ignore_only_selected_sources_on_the_same_track() {
        let scene = scene_with_keys();
        let transform = rows(&scene, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        let mut editor = selected_editor(&scene, &transform, &transform.keys[0]);
        editor.start_retime(&scene, 10.0).unwrap();
        assert!(editor
            .pending_commands(&scene)
            .unwrap_err()
            .to_string()
            .contains("unselected"));
        editor.cancel();
        // Selection order is deliberately reversed. All removals must precede insertions.
        for key in transform.keys.iter().rev() {
            editor
                .change_selection(
                    &scene,
                    transform.track.clone(),
                    key.clone(),
                    SelectionMode::Add,
                )
                .unwrap();
        }
        editor.start_retime(&scene, 10.0).unwrap();
        let mut moved = scene.clone();
        moved
            .execute_batch(
                moved.project_id,
                moved.revision,
                editor.pending_commands(&moved).unwrap(),
                false,
            )
            .unwrap();
        for (source, frame) in transform.keys.iter().zip([10.0, 20.0]) {
            let mut expected = source.clone();
            *expected.frame_mut() = frame;
            assert_eq!(read_key(&moved, &transform.track, frame), Some(expected));
        }
        assert!(read_key(&moved, &transform.track, 0.0).is_none());
        let shape = rows(&scene, ObjectFilter::All, PropertyFilter::ShapeKeys).remove(0);
        let mut editor = selected_editor(&scene, &shape, &shape.keys[0]);
        editor.start_retime(&scene, 5.0).unwrap();
        assert!(
            editor.pending_commands(&scene).is_ok(),
            "other tracks may occupy the same frame"
        );
        let mut malformed = editor.retime.clone().unwrap();
        malformed.sources.push(malformed.sources[0].clone());
        assert!(malformed.commands(&scene).is_err());
    }

    #[test]
    fn multi_retime_rejects_invalid_offsets_and_f32_collapse_preserving_exact_subframes() {
        let mut scene = scene_with_keys();
        let before = scene.summary().unwrap();
        for offset in [
            0.0,
            f64::NAN,
            f64::INFINITY,
            f64::NEG_INFINITY,
            -1.0,
            1_000_001.0,
            f64::MAX,
            0.000001,
        ] {
            let mut editor = all_selected(&scene);
            editor.start_retime(&scene, offset).unwrap();
            assert!(editor.dirty());
            assert!(
                editor.pending_commands(&scene).is_err(),
                "invalid offset {offset}"
            );
            assert!(editor.preview_retime(&scene).is_err());
            assert!(editor.preview_scene(&scene).is_none());
            assert_eq!(scene.summary().unwrap(), before);
        }
        let shape = rows(&scene, ObjectFilter::All, PropertyFilter::ShapeKeys).remove(0);
        for frame in [0.0, 5.125, 1_000_000.0] {
            let mut editor = selected_editor(&scene, &shape, &shape.keys[0]);
            editor.start_retime(&scene, f64::from(frame) - 5.0).unwrap();
            editor.preview_retime(&scene).unwrap();
            assert_eq!(editor.preview_scene(&scene).unwrap().current_frame, frame);
            assert_eq!(scene.animation_settings.frame_end, 120.0);
            assert_eq!(scene.current_frame, 0.0);
        }
        let transform = rows(&scene, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        let mut close_key = transform.keys[0].clone();
        *close_key.frame_mut() = 0.00002;
        scene
            .execute(set_key_command(&transform.track, &close_key))
            .unwrap();
        let mut editor = selected_editor(&scene, &transform, &transform.keys[0]);
        editor
            .change_selection(
                &scene,
                transform.track.clone(),
                close_key,
                SelectionMode::Add,
            )
            .unwrap();
        editor.start_retime(&scene, 999_999.0).unwrap();
        assert!(editor
            .pending_commands(&scene)
            .unwrap_err()
            .to_string()
            .contains("collapse"));
        let mut large_key = transform.keys[1].clone();
        *large_key.frame_mut() = 999_999.0;
        scene
            .execute(set_key_command(&transform.track, &large_key))
            .unwrap();
        editor.select(&scene, transform.track, large_key);
        editor.start_retime(&scene, 0.001).unwrap();
        assert!(
            editor.pending_commands(&scene).is_err(),
            "offset collapsed back onto its f32 source"
        );
    }

    #[test]
    fn multi_selection_is_exact_add_toggle_replace_and_never_discards_dirty_edits() {
        let scene = duplicate_fixture();
        let tracks = rows(&scene, ObjectFilter::All, PropertyFilter::All);
        let first = &tracks[0];
        let mut editor = selected_editor(&scene, first, &first.keys[0]);
        let before = scene.summary().unwrap();
        editor
            .change_selection(
                &scene,
                first.track.clone(),
                first.keys[0].clone(),
                SelectionMode::Add,
            )
            .unwrap();
        assert_eq!(editor.selection.len(), 1);
        for row in tracks.iter().skip(1) {
            editor
                .change_selection(
                    &scene,
                    row.track.clone(),
                    row.keys[0].clone(),
                    SelectionMode::Add,
                )
                .unwrap();
        }
        assert_eq!(editor.selection.len(), tracks.len());
        assert!(!editor.dirty() && editor.selected.is_none());
        editor.object_filter = ObjectFilter::Active;
        editor.property_filter = PropertyFilter::Transform;
        editor.reconcile(&scene);
        assert_eq!(
            editor.selection.len(),
            tracks.len(),
            "hidden tracks stay explicitly selected"
        );
        editor
            .change_selection(
                &scene,
                first.track.clone(),
                first.keys[0].clone(),
                SelectionMode::Toggle,
            )
            .unwrap();
        assert_eq!(editor.selection.len(), tracks.len() - 1);
        editor
            .change_selection(
                &scene,
                first.track.clone(),
                first.keys[0].clone(),
                SelectionMode::Replace,
            )
            .unwrap();
        assert_eq!(editor.selection.len(), 1);
        editor
            .selected
            .as_mut()
            .unwrap()
            .edited
            .set_interpolation(Interpolation::Step);
        assert!(editor.start_retime(&scene, 1.0).is_err());
        assert!(editor
            .change_selection(
                &scene,
                first.track.clone(),
                first.keys[1].clone(),
                SelectionMode::Replace
            )
            .is_err());
        assert!(editor.dirty());
        editor.cancel();
        assert!(editor.start_retime(&scene, 1.0).is_err());
        editor.select(&scene, first.track.clone(), first.keys[0].clone());
        editor.start_retime(&scene, 1.0).unwrap();
        assert!(editor.start_duplicate(&scene, 20.0).is_err());
        assert!(editor
            .change_selection(
                &scene,
                first.track.clone(),
                first.keys[1].clone(),
                SelectionMode::Add
            )
            .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            SelectionMode::Replace.with_modifiers(egui::Modifiers::SHIFT),
            SelectionMode::Add
        );
        assert_eq!(
            SelectionMode::Add.with_modifiers(egui::Modifiers::CTRL),
            SelectionMode::Toggle
        );
    }

    #[test]
    fn multi_retime_preview_and_publication_reject_stale_snapshot_project_and_destinations() {
        let fixture = duplicate_fixture();
        let mut editor = all_selected(&fixture);
        editor.start_retime(&fixture, 10.0).unwrap();
        editor.preview_retime(&fixture).unwrap();
        editor.retime.as_mut().unwrap().offset = 10.25;
        assert!(editor.preview_scene(&fixture).is_none());
        editor.preview_retime(&fixture).unwrap();
        let mut changed = fixture.clone();
        changed
            .execute(Command::Rename {
                object_id: ObjectId(1),
                name: "Unrelated change".into(),
            })
            .unwrap();
        assert!(editor.preview_scene(&changed).is_none());
        assert!(editor.pending_commands(&changed).is_ok());
        let destination = editor
            .retime
            .as_ref()
            .unwrap()
            .destinations(&changed)
            .unwrap()[0]
            .clone();
        changed
            .execute(set_key_command(&destination.track, &destination.key))
            .unwrap();
        assert!(editor.pending_commands(&changed).is_err());
        assert!(editor.preview_retime(&changed).is_err());
        assert!(editor.retime_preview.is_none());
        let mut foreign = fixture.clone();
        foreign.project_id = uuid::Uuid::new_v4();
        assert!(editor.pending_commands(&foreign).is_err());
        editor.reconcile(&foreign);
        assert!(!editor.dirty() && editor.selection.is_empty());
        for source in all_selected(&fixture).selection {
            let mut editor = all_selected(&fixture);
            editor.start_retime(&fixture, 10.0).unwrap();
            editor.preview_retime(&fixture).unwrap();
            let mut changed = fixture.clone();
            changed
                .execute(source.draft(source.key.clone()).remove_command())
                .unwrap();
            assert!(editor.pending_commands(&changed).is_err());
            assert!(editor.preview_scene(&changed).is_none());
            editor.reconcile(&changed);
            assert!(
                !editor.dirty() && editor.selection.is_empty() && editor.retime_preview.is_none()
            );
            let mut editor = all_selected(&fixture);
            editor.start_retime(&fixture, 10.0).unwrap();
            let mut altered = source.key.clone();
            match &mut altered {
                KeyValue::Transform(key) => key.transform.translation[0] += 0.25,
                KeyValue::Shape(key) => key.weight = 0.75,
                KeyValue::Property(key) => match &mut key.value {
                    ezee_core::PropertyValue::Scalar(value) => {
                        *value = if matches!(&source.track.property, Property::Keyed(target) if crate::property_animation::step_required(target))
                        {
                            *value + 1.0
                        } else {
                            0.7
                        }
                    }
                    ezee_core::PropertyValue::Vector3(value) => value[0] = 0.75,
                    ezee_core::PropertyValue::Boolean(value) => *value = !*value,
                },
            }
            let mut changed = fixture.clone();
            changed
                .execute(set_key_command(&source.track, &altered))
                .unwrap();
            assert!(
                editor.pending_commands(&changed).is_err(),
                "a changed source value must invalidate the exact snapshot"
            );
        }
    }

    #[test]
    fn multi_retime_controls_publish_names_support_keyboard_and_own_shortcuts() {
        fn key(key: egui::Key) -> egui::Event {
            egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }
        }
        fn focused(output: &egui::FullOutput) -> Option<&str> {
            let tree = output.platform_output.accesskit_update.as_ref()?;
            tree.nodes
                .iter()
                .find(|(id, _)| *id == tree.focus)
                .and_then(|(_, node)| node.label())
        }
        fn draw(
            ctx: &egui::Context,
            draft: &mut RetimeDraft,
            events: Vec<egui::Event>,
        ) -> (egui::FullOutput, DuplicateActions) {
            let mut actions = DuplicateActions::default();
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 400.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        let start = ui.next_widget_position();
                        actions = retime_controls(ui, draft);
                        let rect = egui::Rect::from_min_max(
                            start,
                            egui::pos2(ui.max_rect().right(), ui.next_widget_position().y),
                        );
                        ctx.data_mut(|data| data.insert_temp(keyframe_focus_rect_id(), rect));
                    });
                },
            );
            (output, actions)
        }
        let scene = duplicate_fixture();
        let mut editor = all_selected(&scene);
        editor.start_retime(&scene, 1.0).unwrap();
        let mut draft = editor.retime.unwrap();
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let (output, _) = draw(&ctx, &mut draft, vec![]);
        let tree = output.platform_output.accesskit_update.unwrap();
        let labels = [
            "Selected keys frame offset",
            "Preview selected key retime",
            "Apply selected key retime",
            "Cancel selected key retime",
        ];
        for label in labels {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(label)),
                "missing {label}"
            );
        }
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..16 {
            let _ = draw(&ctx, &mut draft, vec![key(egui::Key::Tab)]);
            let (output, _) = draw(&ctx, &mut draft, vec![]);
            if let Some(label) = focused(&output) {
                seen.insert(label.to_owned());
                assert!(
                    keyframe_owns_keyboard_focus(&ctx),
                    "focused animation controls own global shortcuts"
                );
                if label == labels[0] {
                    let before = draft.offset;
                    let _ = draw(&ctx, &mut draft, vec![key(egui::Key::ArrowUp)]);
                    assert!(draft.offset > before);
                } else if labels.contains(&label) {
                    let (_, actions) = draw(&ctx, &mut draft, vec![key(egui::Key::Enter)]);
                    assert!(match label {
                        "Preview selected key retime" => actions.preview,
                        "Apply selected key retime" => actions.apply,
                        _ => actions.cancel,
                    });
                }
            }
        }
        for label in labels {
            assert!(seen.contains(label), "Tab did not reach {label}: {seen:?}");
        }
        if let Some(focused) = ctx.memory(|memory| memory.focused()) {
            ctx.memory_mut(|memory| memory.surrender_focus(focused));
        }
        assert!(!keyframe_owns_keyboard_focus(&ctx));
    }

    #[test]
    fn exact_key_list_supports_keyboard_add_and_toggle_without_rounding() {
        fn key(key: egui::Key) -> egui::Event {
            egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }
        }
        fn draw(
            ctx: &egui::Context,
            editor: &mut KeyframeEditor,
            tracks: &[TrackRow],
            events: Vec<egui::Event>,
        ) -> (egui::FullOutput, Option<(Track, KeyValue, SelectionMode)>) {
            let mut selected = None;
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 400.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        selected = selection_controls(ui, editor, tracks);
                    });
                },
            );
            (output, selected)
        }
        let mut scene = scene_with_keys();
        let track = rows(&scene, ObjectFilter::All, PropertyFilter::Transform)
            .remove(0)
            .track;
        let mut keyframe = read_key(&scene, &track, 0.0).unwrap();
        *keyframe.frame_mut() = 3.125;
        scene.execute(set_key_command(&track, &keyframe)).unwrap();
        let mut tracks = rows(&scene, ObjectFilter::All, PropertyFilter::Transform);
        tracks[0].keys.retain(|key| key.frame() == 3.125);
        for mode in [SelectionMode::Add, SelectionMode::Toggle] {
            let ctx = egui::Context::default();
            ctx.enable_accesskit();
            let mut editor = KeyframeEditor {
                selection_mode: mode,
                ..Default::default()
            };
            let _ = draw(&ctx, &mut editor, &tracks, vec![]);
            let mut chosen = None;
            for _ in 0..30 {
                let _ = draw(&ctx, &mut editor, &tracks, vec![key(egui::Key::Tab)]);
                let (output, _) = draw(&ctx, &mut editor, &tracks, vec![]);
                let focused = output
                    .platform_output
                    .accesskit_update
                    .as_ref()
                    .and_then(|tree| tree.nodes.iter().find(|(id, _)| *id == tree.focus))
                    .and_then(|(_, node)| node.label())
                    .unwrap_or("");
                if focused.contains("Select exact animation key")
                    || focused.starts_with("Select animation key ")
                {
                    let (_, selected) =
                        draw(&ctx, &mut editor, &tracks, vec![key(egui::Key::Enter)]);
                    if selected.is_some() {
                        chosen = selected;
                        break;
                    }
                }
            }
            let (selected_track, selected_key, selected_mode) =
                chosen.expect("exact key list must activate from keyboard");
            assert_eq!(selected_track, track);
            assert_eq!(selected_key.frame(), 3.125);
            assert_eq!(selected_mode, mode);
        }
    }

    #[test]
    fn multi_retime_draft_blocks_agent_writes_and_cancel_restores_committed_reads() {
        let mut scene = duplicate_fixture();
        let mut editor = all_selected(&scene);
        let before = scene.summary().unwrap();
        editor.start_retime(&scene, 10.0).unwrap();
        editor.preview_retime(&scene).unwrap();
        let state = crate::EditorState {
            dirty: true,
            pending_drafts: editor.dirty(),
            pending_document_action: false,
            active_render_jobs: 0,
        };
        let request = serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
            "project_id":scene.project_id,"expected_revision":scene.revision,"commands":[{"command":"scene.rename","args":{"object_id":1,"name":"Blocked"}}]
        }}).to_string();
        let response: serde_json::Value =
            serde_json::from_str(&crate::agent_bridge::dispatch(&mut scene, &request, &state))
                .unwrap();
        assert_eq!(response["error"]["data"]["code"], "ui_busy");
        assert_eq!(scene.summary().unwrap(), before);
        editor.cancel();
        assert!(!editor.dirty() && editor.preview_scene(&scene).is_none());
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn duplicate_all_key_types_preview_cancel_apply_save_history_and_replay_preserve_source() {
        let fixture = duplicate_fixture();
        let dir = tempfile::tempdir().unwrap();
        for (index, row) in rows(&fixture, ObjectFilter::All, PropertyFilter::All)
            .iter()
            .enumerate()
        {
            for (key_index, original) in row.keys.iter().enumerate() {
                let mut scene = fixture.clone();
                let mut editor = selected_editor(&scene, row, original);
                let before = scene.summary().unwrap();
                let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
                let mut expected = original.clone();
                *expected.frame_mut() = 17.25;
                editor.start_duplicate(&scene, 17.25).unwrap();
                assert!(editor.dirty());
                let commands = editor.pending_commands(&scene).unwrap();
                assert_eq!(commands.len(), 1);
                assert!(matches!(
                    &commands[0],
                    Command::SetTransformKeyframe { .. }
                        | Command::SetShapeKeyKeyframe { .. }
                        | Command::SetPropertyKeyframe { .. }
                ));
                editor.preview_duplicate(&scene).unwrap();
                let preview = editor.preview_scene(&scene).unwrap();
                assert_eq!(preview.current_frame, 17.25);
                assert_eq!(
                    read_key(preview, &row.track, original.frame()),
                    Some(original.clone())
                );
                assert_eq!(read_key(preview, &row.track, 17.25), Some(expected.clone()));
                assert_eq!(scene.summary().unwrap(), before);
                assert_eq!(scene.animation_settings, fixture.animation_settings);
                assert_eq!(
                    serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                    journal
                );
                editor.cancel();
                assert!(!editor.dirty() && editor.preview_scene(&scene).is_none());
                assert_eq!(scene.summary().unwrap(), before);
                editor.select(&scene, row.track.clone(), original.clone());
                editor.start_duplicate(&scene, 17.25).unwrap();
                scene
                    .execute_batch(
                        scene.project_id,
                        scene.revision,
                        editor.pending_commands(&scene).unwrap(),
                        false,
                    )
                    .unwrap();
                let after = scene.digest().unwrap();
                assert_eq!(
                    read_key(&scene, &row.track, original.frame()),
                    Some(original.clone())
                );
                assert_eq!(read_key(&scene, &row.track, 17.25), Some(expected.clone()));
                scene.undo().unwrap();
                assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
                assert!(scene.can_redo());
                editor.preview_duplicate(&scene).unwrap();
                let commands = editor.pending_commands(&scene).unwrap();
                assert!(crate::session::save_document(
                    &mut scene,
                    commands,
                    &dir.path().join("missing/duplicate.ezee")
                )
                .is_err());
                assert!(scene.can_redo() && editor.dirty());
                assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
                let path = dir
                    .path()
                    .join(format!("duplicate-{index}-{key_index}.ezee"));
                let commands = editor.pending_commands(&scene).unwrap();
                crate::session::save_document(&mut scene, commands, &path).unwrap();
                assert_eq!(scene.digest().unwrap(), after);
                assert_eq!(Scene::open(path).unwrap().digest().unwrap(), after);
                assert_eq!(
                    read_key(&scene, &row.track, original.frame()),
                    Some(original.clone())
                );
                assert_eq!(read_key(&scene, &row.track, 17.25), Some(expected));
                scene.undo().unwrap();
                assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
                scene.redo().unwrap();
                assert_eq!(scene.digest().unwrap(), after);
                let log = scene.command_log_file().unwrap();
                let base = dir.path().join("replay-base.ezee");
                std::fs::write(&base, serde_json::to_vec(&log.base).unwrap()).unwrap();
                let mut replay = Scene::open(base).unwrap();
                replay.replay_command_log(&log, false).unwrap();
                assert_eq!(replay.digest().unwrap(), after);
            }
        }
    }

    #[test]
    fn duplicate_invalid_occupied_and_source_frames_reject_without_consuming_history() {
        let scene = duplicate_fixture();
        for row in rows(&scene, ObjectFilter::All, PropertyFilter::All) {
            let original = &row.keys[0];
            for destination in [
                original.frame(),
                original.frame() + KEY_EPSILON * 0.5,
                -1.0,
                1_000_001.0,
                f32::NAN,
                f32::INFINITY,
                f32::NEG_INFINITY,
            ] {
                let before = scene.summary().unwrap();
                let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
                let mut editor = selected_editor(&scene, &row, original);
                editor.start_duplicate(&scene, destination).unwrap();
                assert!(editor.dirty());
                assert!(editor.pending_commands(&scene).is_err());
                assert!(editor.preview_duplicate(&scene).is_err());
                assert!(editor.preview_scene(&scene).is_none());
                assert_eq!(scene.summary().unwrap(), before);
                assert_eq!(
                    serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                    journal
                );
            }
        }
        let row = rows(&scene, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        let mut editor = selected_editor(&scene, &row, &row.keys[0]);
        editor.start_duplicate(&scene, 10.0).unwrap();
        assert!(editor
            .pending_commands(&scene)
            .unwrap_err()
            .to_string()
            .contains("occupies"));
        // A key at a range endpoint is valid when that track has no such key.
        let shape = rows(&scene, ObjectFilter::All, PropertyFilter::ShapeKeys).remove(0);
        for frame in [0.0, 1_000_000.0] {
            let mut editor = selected_editor(&scene, &shape, &shape.keys[0]);
            editor.start_duplicate(&scene, frame).unwrap();
            editor.preview_duplicate(&scene).unwrap();
            assert_eq!(editor.preview_scene(&scene).unwrap().current_frame, frame);
            assert_eq!(scene.animation_settings.frame_end, 120.0);
        }
    }

    #[test]
    fn duplicate_preview_rejects_stale_changed_removed_and_foreign_sources_and_collisions() {
        let fixture = duplicate_fixture();
        for row in rows(&fixture, ObjectFilter::All, PropertyFilter::All) {
            let original = &row.keys[0];
            let mut editor = selected_editor(&fixture, &row, original);
            editor.start_duplicate(&fixture, 18.0).unwrap();
            editor.preview_duplicate(&fixture).unwrap();
            *editor.selected.as_mut().unwrap().edited.frame_mut() = 19.0;
            assert!(editor.preview_scene(&fixture).is_none());
            editor.reconcile(&fixture);
            assert!(editor.preview.is_none());
            editor.preview_duplicate(&fixture).unwrap();
            let mut foreign = fixture.clone();
            foreign.project_id = uuid::Uuid::new_v4();
            assert!(editor.preview_scene(&foreign).is_none());
            assert!(editor.pending_commands(&foreign).is_err());
            let mut changed = fixture.clone();
            changed
                .execute(Command::Rename {
                    object_id: ObjectId(1),
                    name: "Unrelated change".into(),
                })
                .unwrap();
            assert!(editor.preview_scene(&changed).is_none());
            assert!(editor.pending_commands(&changed).is_ok());
            // A destination authored after preview invalidates and rejects it.
            changed
                .execute_batch(
                    changed.project_id,
                    changed.revision,
                    editor.pending_commands(&changed).unwrap(),
                    false,
                )
                .unwrap();
            assert!(editor.preview_scene(&changed).is_none());
            assert!(editor.pending_commands(&changed).is_err());
            assert!(editor.preview_duplicate(&changed).is_err());
            assert!(editor.preview.is_none());
            let mut removed = fixture.clone();
            removed
                .execute(editor.selected.as_ref().unwrap().remove_command())
                .unwrap();
            assert!(editor.pending_commands(&removed).is_err());
            editor.reconcile(&removed);
            assert!(!editor.dirty() && editor.selected.is_none() && editor.preview.is_none());
            let mut editor = selected_editor(&fixture, &row, original);
            editor.start_duplicate(&fixture, 18.0).unwrap();
            let mut changed = fixture.clone();
            let mut edit = draft_at(&changed, row.track.property.clone(), original.frame());
            edit.track = row.track.clone();
            let new_interpolation = if original.interpolation() == Interpolation::Linear {
                Interpolation::Step
            } else {
                Interpolation::Linear
            };
            edit.edited.set_interpolation(new_interpolation);
            // Step-only property keys are altered by removing the source instead.
            if matches!(&row.track.property, Property::Keyed(target) if crate::property_animation::step_required(target))
            {
                changed.execute(edit.remove_command()).unwrap();
            } else {
                changed
                    .execute_batch(
                        changed.project_id,
                        changed.revision,
                        edit.commands(&changed).unwrap(),
                        false,
                    )
                    .unwrap();
            }
            assert!(editor.pending_commands(&changed).is_err());
            editor.reconcile(&changed);
            assert!(editor.selected.is_none());
        }
    }

    #[test]
    fn duplicate_cannot_copy_uncommitted_edits_or_mutate_copied_values() {
        let scene = scene_with_keys();
        let row = rows(&scene, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        let mut editor = KeyframeEditor::default();
        assert!(editor.start_duplicate(&scene, 20.0).is_err());
        editor.select(&scene, row.track.clone(), row.keys[0].clone());
        editor
            .selected
            .as_mut()
            .unwrap()
            .edited
            .set_interpolation(Interpolation::Step);
        assert!(editor.start_duplicate(&scene, 20.0).is_err());
        assert_eq!(editor.selected.as_ref().unwrap().mode, KeyEditMode::Edit);
        editor.select(&scene, row.track.clone(), row.keys[0].clone());
        editor.start_duplicate(&scene, 20.0).unwrap();
        editor.preview_duplicate(&scene).unwrap();
        editor
            .selected
            .as_mut()
            .unwrap()
            .edited
            .set_interpolation(Interpolation::Step);
        assert!(editor.preview_scene(&scene).is_none());
        assert!(editor.pending_commands(&scene).is_err());
        assert!(editor.preview_duplicate(&scene).is_err());
        assert!(editor.preview.is_none());
    }

    #[test]
    fn duplicate_draft_blocks_agent_writes_without_mutating_document() {
        let mut scene = scene_with_keys();
        let row = rows(&scene, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        let mut editor = selected_editor(&scene, &row, &row.keys[0]);
        editor.start_duplicate(&scene, 20.0).unwrap();
        let before = scene.summary().unwrap();
        let state = crate::EditorState {
            dirty: true,
            pending_drafts: editor.dirty(),
            pending_document_action: false,
            active_render_jobs: 0,
        };
        let request =
            serde_json::json!({"jsonrpc":"2.0","id":1,"method":"command.execute","params":{
                "project_id":scene.project_id,"expected_revision":scene.revision,
                "commands":[{"command":"scene.rename","args":{"object_id":1,"name":"Blocked"}}]
            }})
            .to_string();
        let response: serde_json::Value =
            serde_json::from_str(&crate::agent_bridge::dispatch(&mut scene, &request, &state))
                .unwrap();
        assert_eq!(response["error"]["data"]["code"], "ui_busy");
        assert_eq!(scene.summary().unwrap(), before);
    }

    #[test]
    fn duplicate_controls_publish_names_and_support_keyboard_destination_and_actions() {
        fn draw(
            ctx: &egui::Context,
            draft: &mut KeyDraft,
            events: Vec<egui::Event>,
        ) -> (egui::FullOutput, DuplicateActions) {
            let mut actions = DuplicateActions::default();
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(1100.0, 400.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        actions = duplicate_controls(ui, draft);
                    });
                },
            );
            (output, actions)
        }
        fn key(key: egui::Key) -> egui::Event {
            egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }
        }
        fn focus(output: &egui::FullOutput) -> Option<&str> {
            let tree = output.platform_output.accesskit_update.as_ref()?;
            tree.nodes
                .iter()
                .find(|(id, _)| *id == tree.focus)
                .and_then(|(_, node)| node.label())
        }
        let scene = scene_with_keys();
        let mut draft = draft_at(&scene, Property::Transform, 0.0);
        draft.mode = KeyEditMode::Duplicate;
        *draft.edited.frame_mut() = 17.0;
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let (output, _) = draw(&ctx, &mut draft, vec![]);
        let tree = output.platform_output.accesskit_update.unwrap();
        for label in [
            "Duplicate key destination frame",
            "Preview duplicate keyframe",
            "Apply duplicate keyframe",
            "Cancel duplicate keyframe",
        ] {
            assert!(
                tree.nodes
                    .iter()
                    .any(|(_, node)| node.label() == Some(label)),
                "missing named control {label}"
            );
        }
        let mut seen = std::collections::BTreeSet::new();
        for _ in 0..16 {
            let _ = draw(&ctx, &mut draft, vec![key(egui::Key::Tab)]);
            let (output, _) = draw(&ctx, &mut draft, vec![]);
            if let Some(label) = focus(&output) {
                seen.insert(label.to_owned());
                if label == "Duplicate key destination frame" {
                    let before = draft.edited.frame();
                    let _ = draw(&ctx, &mut draft, vec![key(egui::Key::ArrowUp)]);
                    assert!(draft.edited.frame() > before);
                } else if label.ends_with("duplicate keyframe") {
                    let (_, actions) = draw(&ctx, &mut draft, vec![key(egui::Key::Enter)]);
                    assert!(match label {
                        "Preview duplicate keyframe" => actions.preview,
                        "Apply duplicate keyframe" => actions.apply,
                        _ => actions.cancel,
                    });
                }
            }
        }
        for label in [
            "Duplicate key destination frame",
            "Preview duplicate keyframe",
            "Apply duplicate keyframe",
            "Cancel duplicate keyframe",
        ] {
            assert!(seen.contains(label), "Tab did not reach {label}: {seen:?}");
        }
    }

    #[test]
    fn keyframe_edit_controls_publish_named_accesskit_values_and_keyboard_edits() {
        fn draw(
            ctx: &egui::Context,
            frame: &mut f32,
            value: &mut KeyValue,
            events: Vec<egui::Event>,
        ) -> (egui::FullOutput, egui::Response) {
            let mut response = None;
            let output = ctx.run(
                egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        egui::vec2(800.0, 400.0),
                    )),
                    events,
                    ..Default::default()
                },
                |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| {
                        response = Some(key_frame_control(ui, frame));
                        interpolation_ui(ui, value);
                    });
                },
            );
            (output, response.expect("frame control"))
        }
        let ctx = egui::Context::default();
        ctx.enable_accesskit();
        let mut frame = 12.0;
        let mut value = KeyValue::Shape(ShapeKeyKeyframe {
            frame: 12.0,
            weight: 0.5,
            interpolation: Interpolation::Linear,
        });
        let (output, response) = draw(&ctx, &mut frame, &mut value, vec![]);
        let tree = output
            .platform_output
            .accesskit_update
            .expect("keyframe controls publish an AccessKit tree");
        let node = &tree
            .nodes
            .iter()
            .find(|(id, _)| *id == response.id.value().into())
            .expect("frame AccessKit node")
            .1;
        assert_eq!(node.label(), Some("Keyframe number"));
        assert_eq!(node.role(), egui::accesskit::Role::SpinButton);
        assert_eq!(node.numeric_value(), Some(12.0));
        assert!(!node.labelled_by().is_empty());
        assert!(tree.nodes.iter().any(|(_, node)| node
            .label()
            .is_some_and(|label| label.contains("Key interpolation"))));
        response.request_focus();
        let (_, focused) = draw(&ctx, &mut frame, &mut value, vec![]);
        assert!(
            focused.has_focus(),
            "keyframe control is keyboard focusable"
        );
        let (output, focused) = draw(
            &ctx,
            &mut frame,
            &mut value,
            vec![egui::Event::Key {
                key: egui::Key::ArrowUp,
                physical_key: Some(egui::Key::ArrowUp),
                pressed: true,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            }],
        );
        assert!(frame > 12.0, "ArrowUp edits the focused frame value");
        assert!(
            output.shapes.iter().any(|shape| matches!(
                &shape.shape,
                egui::epaint::Shape::Rect(rect)
                    if rect.stroke.color == ACCENT && rect.stroke.width == 2.0
                        && rect.rect == focused.rect.expand(2.0)
            )),
            "focused keyframe control has the shared visible outline"
        );
    }

    fn scene_with_keys() -> Scene {
        let mut scene = Scene::default();
        scene
            .execute(Command::CreateCube {
                name: "Animated cube".into(),
                size: 2.0,
            })
            .unwrap();
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame: 0.0,
                    transform: ezee_core::Transform::default(),
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe: TransformKeyframe {
                    frame: 10.0,
                    transform: ezee_core::Transform {
                        translation: [2.0, 0.0, 0.0],
                        ..Default::default()
                    },
                    interpolation: Interpolation::Step,
                },
            })
            .unwrap();
        let shape_key_id = match scene
            .execute(Command::AddShapeKey {
                object_id: ObjectId(1),
                name: "Stretch".into(),
            })
            .unwrap()
            .results
            .pop()
            .unwrap()
        {
            ezee_core::CommandResult::AnimationChanged {
                shape_key_id: Some(id),
                ..
            } => id,
            result => panic!("unexpected shape key result: {result:?}"),
        };
        scene
            .execute(Command::SetShapeKeyKeyframe {
                object_id: ObjectId(1),
                shape_key_id,
                frame: 5.0,
                weight: 0.5,
                interpolation: Interpolation::Linear,
            })
            .unwrap();
        scene
    }

    #[test]
    fn filters_expose_transform_and_shape_tracks() {
        let scene = scene_with_keys();
        assert_eq!(
            rows(&scene, ObjectFilter::Active, PropertyFilter::All).len(),
            2
        );
        assert_eq!(
            rows(&scene, ObjectFilter::Active, PropertyFilter::Transform).len(),
            1
        );
        assert_eq!(
            rows(&scene, ObjectFilter::Active, PropertyFilter::ShapeKeys).len(),
            1
        );
        assert_eq!(
            rows(&scene, ObjectFilter::All, PropertyFilter::All).len(),
            2
        );
        assert_eq!(
            rows(
                &scene,
                ObjectFilter::Object(ObjectId(99)),
                PropertyFilter::All
            )
            .len(),
            0
        );
    }

    #[test]
    fn retiming_and_interpolation_are_one_atomic_command_batch() {
        let mut scene = scene_with_keys();
        let track = Track {
            object: ObjectId(1),
            property: Property::Transform,
        };
        let original = read_key(&scene, &track, 0.0).unwrap();
        let mut edited = original.clone();
        let KeyValue::Transform(keyframe) = &mut edited else {
            panic!("expected transform key")
        };
        keyframe.frame = 3.5;
        keyframe.interpolation = Interpolation::Step;
        let draft = KeyDraft {
            project: scene.project_id,
            track: track.clone(),
            original,
            edited,
            mode: KeyEditMode::Edit,
        };
        let commands = draft.commands(&scene).unwrap();
        assert_eq!(commands.len(), 2);
        scene
            .execute_batch_from(
                scene.project_id,
                scene.revision,
                commands,
                false,
                ezee_core::CommandOrigin::new("test", "animation.edit_key"),
            )
            .unwrap();
        assert!(read_key(&scene, &track, 0.0).is_none());
        let KeyValue::Transform(keyframe) = read_key(&scene, &track, 3.5).unwrap() else {
            panic!("expected retimed transform key")
        };
        assert_eq!(keyframe.interpolation, Interpolation::Step);
        scene.undo().unwrap();
        assert!(read_key(&scene, &track, 0.0).is_some());
        assert!(read_key(&scene, &track, 3.5).is_none());
    }

    #[test]
    fn retiming_rejects_an_occupied_destination_without_mutating_scene() {
        let scene = scene_with_keys();
        let track = Track {
            object: ObjectId(1),
            property: Property::Transform,
        };
        let original = read_key(&scene, &track, 0.0).unwrap();
        let mut edited = original.clone();
        *edited.frame_mut() = 10.0;
        let draft = KeyDraft {
            project: scene.project_id,
            track,
            original,
            edited,
            mode: KeyEditMode::Edit,
        };
        let before = scene.summary().unwrap();
        let error = draft.commands(&scene).unwrap_err();
        assert!(error.to_string().contains("occupies"));
        assert_eq!(scene.summary().unwrap(), before);
    }

    fn draft_at(scene: &Scene, property: Property, frame: f32) -> KeyDraft {
        let track = Track {
            object: ObjectId(1),
            property,
        };
        let original = read_key(scene, &track, frame).unwrap();
        KeyDraft {
            project: scene.project_id,
            track,
            original: original.clone(),
            edited: original,
            mode: KeyEditMode::Edit,
        }
    }

    #[test]
    fn shape_weight_edits_save_atomically_and_restore_with_one_undo() {
        let mut scene = scene_with_keys();
        let shape = scene.object(ObjectId(1)).unwrap().shape_keys[0].id;
        let mut draft = draft_at(&scene, Property::ShapeKey(shape), 5.0);
        let KeyValue::Shape(key) = &mut draft.edited else {
            unreachable!()
        };
        key.frame = 7.25;
        key.weight = 0.8;
        key.interpolation = Interpolation::Step;
        let before = scene.summary().unwrap();
        let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
        let dir = tempfile::tempdir().unwrap();
        let commands = draft.commands(&scene).unwrap();
        assert!(crate::session::save_document(
            &mut scene,
            commands.clone(),
            &dir.path().join("missing/key.ezee")
        )
        .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        assert_eq!(
            serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
            journal
        );
        assert!(draft.dirty());
        draft.check_source(&scene).unwrap();
        let path = dir.path().join("key.ezee");
        crate::session::save_document(&mut scene, commands, &path).unwrap();
        let reopened = Scene::open(path).unwrap();
        assert_eq!(
            read_key(&reopened, &draft.track, 7.25),
            Some(draft.edited.clone())
        );
        let after = scene.digest().unwrap();
        scene.undo().unwrap();
        assert_eq!(scene.digest().unwrap(), before["digest"]);
        scene.redo().unwrap();
        assert_eq!(scene.digest().unwrap(), after);
    }

    #[test]
    fn invalid_values_roll_back_removal_and_preserve_history() {
        let mut scene = scene_with_keys();
        let shape = scene.object(ObjectId(1)).unwrap().shape_keys[0].id;
        for property in [Property::Transform, Property::ShapeKey(shape)] {
            let mut draft = draft_at(
                &scene,
                property.clone(),
                if property == Property::Transform {
                    0.0
                } else {
                    5.0
                },
            );
            *draft.edited.frame_mut() = 3.25;
            match &mut draft.edited {
                KeyValue::Transform(key) => key.transform.scale[0] = 0.0,
                KeyValue::Shape(key) => key.weight = 1.5,
                KeyValue::Property(_) => unreachable!("property values are validated by core"),
            }
            let before = scene.summary().unwrap();
            let journal = serde_json::to_value(scene.command_log_file().unwrap()).unwrap();
            assert!(scene
                .execute_batch(
                    scene.project_id,
                    scene.revision,
                    draft.commands(&scene).unwrap(),
                    false
                )
                .is_err());
            assert_eq!(scene.summary().unwrap(), before);
            assert_eq!(
                serde_json::to_value(scene.command_log_file().unwrap()).unwrap(),
                journal
            );
        }
    }

    #[test]
    fn stale_deleted_and_foreign_project_keys_cannot_commit() {
        let mut scene = scene_with_keys();
        let draft = draft_at(&scene, Property::Transform, 0.0);
        let mut foreign = scene.clone();
        foreign.project_id = uuid::Uuid::new_v4();
        assert!(draft.commands(&foreign).is_err());
        scene
            .execute(Command::RemoveTransformKeyframe {
                object_id: ObjectId(1),
                frame: 0.0,
            })
            .unwrap();
        assert!(draft.commands(&scene).is_err());
        scene.undo().unwrap();
        let mut changed = draft.original.clone();
        changed.set_interpolation(Interpolation::Step);
        let KeyValue::Transform(keyframe) = changed else {
            unreachable!()
        };
        scene
            .execute(Command::SetTransformKeyframe {
                object_id: ObjectId(1),
                keyframe,
            })
            .unwrap();
        assert!(draft.commands(&scene).is_err());
        let mut editor = KeyframeEditor {
            selected: Some(draft),
            ..Default::default()
        };
        editor.reconcile(&scene);
        assert!(editor.selected.is_none());
    }

    #[test]
    fn markers_keep_exact_subframes_and_exclude_other_rows_and_outside_range() {
        let scene = scene_with_keys();
        let mut row = rows(&scene, ObjectFilter::All, PropertyFilter::Transform).remove(0);
        *row.keys[0].frame_mut() = 3.25;
        *row.keys[1].frame_mut() = 25.0;
        let plot = egui::Rect::from_min_size(egui::pos2(100.0, 100.0), egui::vec2(400.0, 23.0));
        let point = egui::pos2(frame_x(3.25, plot, 0.0, 20.0), plot.center().y);
        assert_eq!(
            marker_hit(&row, point, plot, 0.0, 20.0).unwrap().frame(),
            3.25
        );
        assert!(marker_hit(&row, point + egui::vec2(0.0, 30.0), plot, 0.0, 20.0).is_none());
        assert!(marker_hit(
            &row,
            egui::pos2(plot.right(), plot.center().y),
            plot,
            0.0,
            20.0
        )
        .is_none());
        assert_eq!(clicked_frame(point.x, plot, 0.0, 20.0), 3.0);
    }

    #[test]
    fn property_rows_filter_modifiers_and_shared_material_face_slots() {
        let mut scene = scene_with_keys();
        scene
            .execute(Command::AddBevel {
                object_id: ObjectId(1),
                name: "Bevel".into(),
                width: 0.1,
                segments: 1,
                profile: 0.5,
                edge_mask: Vec::new(),
                vertex_mask: Vec::new(),
            })
            .unwrap();
        let modifier_id = scene.object(ObjectId(1)).unwrap().modifiers[0].id();
        scene
            .execute(Command::CreateMaterial {
                material: ezee_core::Material {
                    name: "Shared".into(),
                    ..Default::default()
                },
            })
            .unwrap();
        scene
            .execute(Command::AddMaterialSlot {
                object_id: ObjectId(1),
                material: "Shared".into(),
            })
            .unwrap();
        for target in [
            PropertyTarget::Modifier {
                object_id: ObjectId(1),
                modifier_id,
                property: ezee_core::ModifierProperty::BevelWidth,
            },
            PropertyTarget::Material {
                material: "Shared".into(),
                property: ezee_core::MaterialProperty::Roughness,
            },
        ] {
            scene
                .execute(Command::SetPropertyKeyframe {
                    target,
                    keyframe: PropertyKeyframe {
                        frame: 3.25,
                        value: ezee_core::PropertyValue::Scalar(0.2),
                        interpolation: Interpolation::Linear,
                    },
                })
                .unwrap();
        }
        assert_eq!(
            rows(&scene, ObjectFilter::Active, PropertyFilter::All).len(),
            4
        );
        assert_eq!(
            rows(&scene, ObjectFilter::Active, PropertyFilter::Modifiers).len(),
            1
        );
        assert_eq!(
            rows(&scene, ObjectFilter::Active, PropertyFilter::Materials).len(),
            1
        );
        scene
            .execute(Command::CreateCube {
                name: "Unassigned".into(),
                size: 1.0,
            })
            .unwrap();
        assert!(rows(&scene, ObjectFilter::Active, PropertyFilter::Materials).is_empty());
        assert_eq!(
            rows(&scene, ObjectFilter::All, PropertyFilter::Materials).len(),
            1
        );
        let row = rows(&scene, ObjectFilter::All, PropertyFilter::Materials).remove(0);
        assert_eq!(read_key(&scene, &row.track, 3.25).unwrap().frame(), 3.25);
    }

    #[test]
    fn property_key_retime_save_and_invalid_values_are_atomic() {
        let mut scene = scene_with_keys();
        scene
            .execute(Command::CreateMaterial {
                material: ezee_core::Material {
                    name: "Shared".into(),
                    ..Default::default()
                },
            })
            .unwrap();
        let target = PropertyTarget::Material {
            material: "Shared".into(),
            property: ezee_core::MaterialProperty::BaseColor,
        };
        scene
            .execute(Command::SetPropertyKeyframe {
                target: target.clone(),
                keyframe: PropertyKeyframe {
                    frame: 5.0,
                    value: ezee_core::PropertyValue::Vector3([0.1, 0.2, 0.3]),
                    interpolation: Interpolation::Linear,
                },
            })
            .unwrap();
        let row = rows(&scene, ObjectFilter::All, PropertyFilter::Materials).remove(0);
        let original = read_key(&scene, &row.track, 5.0).unwrap();
        let mut draft = KeyDraft {
            project: scene.project_id,
            track: row.track,
            original: original.clone(),
            edited: original,
            mode: KeyEditMode::Edit,
        };
        let KeyValue::Property(key) = &mut draft.edited else {
            unreachable!()
        };
        key.frame = 7.25;
        key.value = ezee_core::PropertyValue::Vector3([0.4, 0.5, 1.5]);
        let before = scene.summary().unwrap();
        assert!(scene
            .execute_batch(
                scene.project_id,
                scene.revision,
                draft.commands(&scene).unwrap(),
                false
            )
            .is_err());
        assert_eq!(scene.summary().unwrap(), before);
        let KeyValue::Property(key) = &mut draft.edited else {
            unreachable!()
        };
        key.value = ezee_core::PropertyValue::Vector3([0.4, 0.5, 0.6]);
        key.interpolation = Interpolation::Step;
        let dir = tempfile::tempdir().unwrap();
        let commands = draft.commands(&scene).unwrap();
        crate::session::save_document(&mut scene, commands, &dir.path().join("retimed.ezee"))
            .unwrap();
        assert!(read_key(&scene, &draft.track, 5.0).is_none());
        assert_eq!(
            read_key(
                &Scene::open(dir.path().join("retimed.ezee")).unwrap(),
                &draft.track,
                7.25
            ),
            Some(draft.edited)
        );
        scene.undo().unwrap();
        assert_eq!(scene.summary().unwrap()["digest"], before["digest"]);
    }
}
