"""Generated typed commands. Run tools/generate_commands.py; do not edit manually."""
from __future__ import annotations

from typing import Any, Literal, TYPE_CHECKING, TypedDict, Union, cast

if TYPE_CHECKING:
    from . import Client

Interpolation = Literal['linear', 'step']


ShapeKeyKeyframeRequired = TypedDict('ShapeKeyKeyframeRequired', {'frame': 'float', 'weight': 'float'})

class ShapeKeyKeyframe(ShapeKeyKeyframeRequired, total=False):
    interpolation: 'Interpolation'


AnimationShapeKeyTrack = TypedDict('AnimationShapeKeyTrack', {'keyframes': 'list[ShapeKeyKeyframe]', 'object_id': 'int', 'shape_key_id': 'int'})


Transform = TypedDict('Transform', {'rotation_degrees': 'list[float]', 'scale': 'list[float]', 'translation': 'list[float]'})


TransformKeyframeRequired = TypedDict('TransformKeyframeRequired', {'frame': 'float', 'transform': 'Transform'})

class TransformKeyframe(TransformKeyframeRequired, total=False):
    interpolation: 'Interpolation'


AnimationTransformTrack = TypedDict('AnimationTransformTrack', {'keyframes': 'list[TransformKeyframe]', 'object_id': 'int'})


AnimationActionRequired = TypedDict('AnimationActionRequired', {'name': 'str'})

class AnimationAction(AnimationActionRequired, total=False):
    shape_key_tracks: 'list[AnimationShapeKeyTrack]'
    transform_tracks: 'list[AnimationTransformTrack]'


AnimationClipRequired = TypedDict('AnimationClipRequired', {'action': 'str', 'action_frame_end': 'float', 'action_frame_start': 'float', 'frame_end': 'float', 'frame_start': 'float', 'name': 'str'})

class AnimationClip(AnimationClipRequired, total=False):
    looped: 'bool'


AnimationSettingsRequired = TypedDict('AnimationSettingsRequired', {})

class AnimationSettings(AnimationSettingsRequired, total=False):
    frame_end: 'float'
    frame_rate: 'float'
    frame_start: 'float'


ArrayModifierRequired = TypedDict('ArrayModifierRequired', {'count': 'int', 'id': 'int', 'name': 'str'})

class ArrayModifier(ArrayModifierRequired, total=False):
    enabled: 'bool'
    object_offset: 'Transform'
    offset: 'list[float]'
    show_render: 'bool'
    show_viewport: 'bool'


BevelBoundaryMode = Literal['closed_only', 'open_interior_edges', 'boundary_vertices']


EdgeRef = TypedDict('EdgeRef', {'from': 'int', 'to': 'int'})


MiterMode = Literal['auto', 'patch', 'sharp']


BevelModifierRequired = TypedDict('BevelModifierRequired', {'enabled': 'bool', 'id': 'int', 'name': 'str', 'profile': 'float', 'segments': 'int', 'show_render': 'bool', 'show_viewport': 'bool', 'width': 'float'})

class BevelModifier(BevelModifierRequired, total=False):
    boundary_mode: 'BevelBoundaryMode'
    clamp_overlap: 'bool'
    edge_mask: 'list[EdgeRef]'
    miter: 'MiterMode'
    profile_curve: "Union['list[list[float]]', 'None']"
    vertex_mask: 'list[int]'


BooleanBounds = TypedDict('BooleanBounds', {'diagonal': 'float', 'max': 'list[float]', 'min': 'list[float]'})


BooleanOperandSide = Literal['left', 'right']


BooleanBoxFaceSource = TypedDict('BooleanBoxFaceSource', {'operand': 'BooleanOperandSide', 'reversed': 'bool', 'source_face_id': 'int'})


BooleanBoxOperation = Literal['union', 'intersection', 'difference']


BooleanMeshSummary = TypedDict('BooleanMeshSummary', {'boundary_edges': 'int', 'bounds': 'BooleanBounds', 'edges': 'int', 'faces': 'int', 'signed_volume': 'float', 'triangles': 'int', 'vertices': 'int', 'volume': 'float'})


GeneralBooleanResultOperation = Literal['union', 'intersection', 'difference']


BooleanModifierRequired = TypedDict('BooleanModifierRequired', {'id': 'int', 'name': 'str', 'operand_object_id': 'int', 'operation': 'GeneralBooleanResultOperation'})

class BooleanModifier(BooleanModifierRequired, total=False):
    enabled: 'bool'
    operand_material_slot: "Union['int', 'None']"
    show_render: 'bool'
    show_viewport: 'bool'


ComponentRemap = TypedDict('ComponentRemap', {'source_id': 'int', 'target_id': 'int'})


ComponentSelectionMode = Literal['vertex', 'edge', 'face']


ComponentTargetsRequired = TypedDict('ComponentTargetsRequired', {})

class ComponentTargets(ComponentTargetsRequired, total=False):
    edges: 'list[EdgeRef]'
    faces: 'list[int]'
    vertices: 'list[int]'


EdgeChainSplit = TypedDict('EdgeChainSplit', {'original': 'EdgeRef', 'replacements': 'list[EdgeRef]', 'vertices': 'list[int]'})


EdgeSplit = TypedDict('EdgeSplit', {'original': 'EdgeRef', 'replacements': 'list[EdgeRef]', 'vertex': 'int'})


EvaluationTarget = Literal['viewport', 'render']


FaceRequired = TypedDict('FaceRequired', {'id': 'int', 'vertices': 'list[int]'})

class Face(FaceRequired, total=False):
    material_slot: "Union['int', 'None']"


FaceUv = TypedDict('FaceUv', {'corners': 'list[list[float]]', 'face_id': 'int'})


PointLight = TypedDict('PointLight', {'color': 'list[float]', 'intensity': 'float', 'name': 'str', 'position': 'list[float]'})


ManagedImage = TypedDict('ManagedImage', {'png_base64': 'str'})


TextureColorSpace = Literal['srgb', 'linear']


TextureRefRequired = TypedDict('TextureRefRequired', {'path': 'str'})

class TextureRef(TextureRefRequired, total=False):
    color_space: 'TextureColorSpace'


MaterialBlendMode = Union["Literal['alpha_mask']", "Literal['opaque']", "Literal['blend']"]


MaterialRequired = TypedDict('MaterialRequired', {'base_color': 'list[float]', 'metallic': 'float', 'name': 'str', 'roughness': 'float'})

class Material(MaterialRequired, total=False):
    ambient_occlusion: 'float'
    base_color_texture: "Union['TextureRef', 'None']"
    blend_mode: 'MaterialBlendMode'
    emission_color: 'list[float]'
    emission_strength: 'float'
    height_scale: 'float'
    height_texture: "Union['TextureRef', 'None']"
    normal_scale: 'float'
    normal_texture: "Union['TextureRef', 'None']"
    transmission: 'float'


NamedUvSetRequired = TypedDict('NamedUvSetRequired', {})

class NamedUvSet(NamedUvSetRequired, total=False):
    faces: 'dict[str, list[list[float]]]'
    seams: 'list[EdgeRef]'


Vertex = TypedDict('Vertex', {'id': 'int', 'position': 'list[float]'})


MeshRequired = TypedDict('MeshRequired', {'faces': 'list[Face]', 'name': 'str', 'next_component_id': 'int', 'vertices': 'list[Vertex]'})

class Mesh(MeshRequired, total=False):
    corner_normals: 'dict[str, list[list[float]]]'
    uv0: 'dict[str, list[list[float]]]'
    uv0_seams: 'list[EdgeRef]'
    uv_sets: 'dict[str, NamedUvSet]'


ShapeKeyBlendMode = Union["Literal['legacy_override']", "Literal['additive']"]


ShapeKeyVertex = TypedDict('ShapeKeyVertex', {'position': 'list[float]', 'vertex_id': 'int'})


ShapeKeyRequired = TypedDict('ShapeKeyRequired', {'id': 'int', 'keyframes': 'list[ShapeKeyKeyframe]', 'name': 'str', 'vertices': 'list[ShapeKeyVertex]'})

class ShapeKey(ShapeKeyRequired, total=False):
    blend_mode: 'ShapeKeyBlendMode'
    default_weight: 'float'


ImportedObjectRequired = TypedDict('ImportedObjectRequired', {'mesh': 'Mesh', 'name': 'str', 'transform': 'Transform', 'transform_keyframes': 'list[TransformKeyframe]'})

class ImportedObject(ImportedObjectRequired, total=False):
    material: "Union['str', 'None']"
    material_slots: 'list[str]'
    shape_keys: 'list[ShapeKey]'


RenderCameraRequired = TypedDict('RenderCameraRequired', {'fov_degrees': 'float', 'position': 'list[float]', 'target': 'list[float]', 'up': 'list[float]'})

class RenderCamera(RenderCameraRequired, total=False):
    aperture_radius: 'float'
    focus_distance: 'float'


ImportedGltfRequired = TypedDict('ImportedGltfRequired', {'lights': 'list[PointLight]', 'materials': 'list[Material]', 'objects': 'list[ImportedObject]'})

class ImportedGltf(ImportedGltfRequired, total=False):
    current_frame: "Union['float', 'None']"
    frame_rate: "Union['float', 'None']"
    managed_images: 'dict[str, ManagedImage]'
    render_camera: "Union['RenderCamera', 'None']"


KnifePoint = Union['KnifePointValue0', 'KnifePointValue1']


KnifeCut = TypedDict('KnifeCut', {'end': 'KnifePoint', 'face_id': 'int', 'start': 'KnifePoint'})


KnifePointValue0 = TypedDict('KnifePointValue0', {'kind': "Literal['vertex']", 'vertex_id': 'int'})


KnifePointValue1 = TypedDict('KnifePointValue1', {'edge': 'EdgeRef', 'kind': "Literal['edge']", 'position': 'float'})


LightPreset = Literal['studio', 'three_point', 'product', 'overcast']


MaterialProperty = Literal['base_color', 'metallic', 'roughness', 'emission_color', 'emission_strength', 'ambient_occlusion']


MeshStats = TypedDict('MeshStats', {'boundary_edges': 'int', 'edges': 'int', 'faces': 'int', 'triangles': 'int', 'vertices': 'int'})


MirrorAxis = Literal['x', 'y', 'z']


MirrorModifierRequired = TypedDict('MirrorModifierRequired', {'id': 'int', 'name': 'str'})

class MirrorModifier(MirrorModifierRequired, total=False):
    axis: 'MirrorAxis'
    bisect: 'bool'
    clipping: 'bool'
    enabled: 'bool'
    merge: 'bool'
    merge_distance: 'float'
    show_render: 'bool'
    show_viewport: 'bool'


ModifierValue0 = TypedDict('ModifierValue0', {'data': 'BooleanModifier', 'type': "Literal['boolean']"})


SimpleDeformAxis = Literal['x', 'y', 'z']


SimpleDeformMode = Literal['bend', 'twist', 'taper']


SimpleDeformModifierRequired = TypedDict('SimpleDeformModifierRequired', {'id': 'int', 'name': 'str'})

class SimpleDeformModifier(SimpleDeformModifierRequired, total=False):
    angle_degrees: 'float'
    axis: 'SimpleDeformAxis'
    enabled: 'bool'
    factor: 'float'
    falloff: 'float'
    length: 'float'
    limits: "Union['list[float]', 'None']"
    mode: 'SimpleDeformMode'
    origin: 'list[float]'
    show_render: 'bool'
    show_viewport: 'bool'


ModifierValue1 = TypedDict('ModifierValue1', {'data': 'SimpleDeformModifier', 'type': "Literal['simple_deform']"})


TransformModifierRequired = TypedDict('TransformModifierRequired', {'id': 'int', 'name': 'str', 'transform': 'Transform'})

class TransformModifier(TransformModifierRequired, total=False):
    enabled: 'bool'
    show_render: 'bool'
    show_viewport: 'bool'


ModifierValue2 = TypedDict('ModifierValue2', {'data': 'TransformModifier', 'type': "Literal['transform']"})


ModifierValue3 = TypedDict('ModifierValue3', {'data': 'BevelModifier', 'type': "Literal['bevel']"})


ModifierValue4 = TypedDict('ModifierValue4', {'data': 'MirrorModifier', 'type': "Literal['mirror']"})


ModifierValue5 = TypedDict('ModifierValue5', {'data': 'ArrayModifier', 'type': "Literal['array']"})


SolidifyModifierRequired = TypedDict('SolidifyModifierRequired', {'id': 'int', 'name': 'str', 'thickness': 'float'})

class SolidifyModifier(SolidifyModifierRequired, total=False):
    enabled: 'bool'
    offset: 'float'
    show_render: 'bool'
    show_viewport: 'bool'


ModifierValue6 = TypedDict('ModifierValue6', {'data': 'SolidifyModifier', 'type': "Literal['solidify']"})


SubdivisionModifierRequired = TypedDict('SubdivisionModifierRequired', {'id': 'int', 'name': 'str'})

class SubdivisionModifier(SubdivisionModifierRequired, total=False):
    enabled: 'bool'
    levels: 'int'
    render_levels: 'int'
    show_render: 'bool'
    show_viewport: 'bool'


ModifierValue7 = TypedDict('ModifierValue7', {'data': 'SubdivisionModifier', 'type': "Literal['subdivision']"})


WeightedNormalModifierRequired = TypedDict('WeightedNormalModifierRequired', {'id': 'int', 'name': 'str'})

class WeightedNormalModifier(WeightedNormalModifierRequired, total=False):
    enabled: 'bool'
    show_render: 'bool'
    show_viewport: 'bool'
    strength: 'float'


ModifierValue8 = TypedDict('ModifierValue8', {'data': 'WeightedNormalModifier', 'type': "Literal['weighted_normal']"})


Modifier = Union['ModifierValue0', 'ModifierValue1', 'ModifierValue2', 'ModifierValue3', 'ModifierValue4', 'ModifierValue5', 'ModifierValue6', 'ModifierValue7', 'ModifierValue8']


ModifierProperty = Literal['simple_deform_angle', 'simple_deform_factor', 'bevel_width', 'bevel_segments', 'bevel_profile', 'bevel_clamp_overlap', 'mirror_merge_distance', 'array_count', 'solidify_thickness', 'solidify_offset', 'subdivision_levels', 'subdivision_render_levels', 'weighted_normal_strength', 'transform_translation_x', 'transform_translation_y', 'transform_translation_z', 'transform_rotation_x', 'transform_rotation_y', 'transform_rotation_z', 'transform_scale_x', 'transform_scale_y', 'transform_scale_z']


ObjectComponentRemap = TypedDict('ObjectComponentRemap', {'faces': 'list[ComponentRemap]', 'source_object_id': 'int', 'vertices': 'list[ComponentRemap]'})


ObjectSelectionOperation = Literal['replace', 'add', 'subtract']


ObjectTransformUpdate = TypedDict('ObjectTransformUpdate', {'object_id': 'int', 'transform': 'Transform'})


PropertyValue = Union['float', 'list[float]', 'bool']


PropertyKeyframeRequired = TypedDict('PropertyKeyframeRequired', {'frame': 'float', 'value': 'PropertyValue'})

class PropertyKeyframe(PropertyKeyframeRequired, total=False):
    interpolation: 'Interpolation'


PropertyTargetValue0 = TypedDict('PropertyTargetValue0', {'modifier_id': 'int', 'object_id': 'int', 'property': 'ModifierProperty', 'type': "Literal['modifier']"})


PropertyTargetValue1 = TypedDict('PropertyTargetValue1', {'material': 'str', 'property': 'MaterialProperty', 'type': "Literal['material']"})


PropertyTarget = Union['PropertyTargetValue0', 'PropertyTargetValue1']


RenderSettingsRequired = TypedDict('RenderSettingsRequired', {})

class RenderSettings(RenderSettingsRequired, total=False):
    camera: 'RenderCamera'
    environment: 'list[float]'
    height: 'int'
    lights: 'list[PointLight]'
    max_bounces: 'int'
    samples: 'int'
    seed: 'int'
    width: 'int'


RolledRimSide = Literal['along_normal', 'against_normal']


SelectionOperation = Literal['all', 'none', 'invert', 'grow', 'shrink', 'linked', 'boundary', 'loop', 'ring']


ShortestPathEndpointsValue0 = TypedDict('ShortestPathEndpointsValue0', {'end': 'int', 'mode': "Literal['vertices']", 'start': 'int'})


ShortestPathEndpointsValue1 = TypedDict('ShortestPathEndpointsValue1', {'end': 'EdgeRef', 'mode': "Literal['edges']", 'start': 'EdgeRef'})


ShortestPathEndpoints = Union['ShortestPathEndpointsValue0', 'ShortestPathEndpointsValue1']


TopologyChangeRequired = TypedDict('TopologyChangeRequired', {'created_faces': 'list[int]', 'created_vertices': 'list[int]', 'removed_edges': 'list[EdgeRef]', 'removed_faces': 'list[int]', 'removed_vertices': 'list[int]', 'selected_edges': 'list[EdgeRef]', 'selected_faces': 'list[int]', 'split_edges': 'list[EdgeSplit]'})

class TopologyChange(TopologyChangeRequired, total=False):
    edge_chains: 'list[EdgeChainSplit]'
    face_remap: 'dict[str, list[int]]'
    selected_vertices: 'list[int]'


TransformChannelsRequired = TypedDict('TransformChannelsRequired', {})

class TransformChannels(TransformChannelsRequired, total=False):
    rotation: 'bool'
    scale: 'bool'
    translation: 'bool'


TransformSpace = Literal['local', 'world']


ObjectDetachedDataRequired = TypedDict('ObjectDetachedDataRequired', {'copied': 'bool', 'face_ids': 'list[int]', 'object_id': 'int', 'source_object_id': 'int', 'source_removed': 'bool', 'vertex_ids': 'list[int]'})

class ObjectDetachedData(ObjectDetachedDataRequired, total=False):
    detached_vertex_splits: 'list[ComponentRemap]'
    source_change: "Union['TopologyChange', 'None']"
    source_vertex_splits: 'list[ComponentRemap]'


ObjectsAttachedData = TypedDict('ObjectsAttachedData', {'baked': 'bool', 'object_id': 'int', 'remaps': 'list[ObjectComponentRemap]', 'removed_object_ids': 'list[int]'})


BooleanUnionAppliedData = TypedDict('BooleanUnionAppliedData', {'removed_object_id': 'int', 'target_object_id': 'int'})


BooleanBoxesAppliedData = TypedDict('BooleanBoxesAppliedData', {'corner_normals_cleared': 'bool', 'face_sources': 'dict[str, BooleanBoxFaceSource]', 'mesh': 'BooleanMeshSummary', 'operation': 'BooleanBoxOperation', 'removed_object_id': 'int', 'target_object_id': 'int', 'tolerance': 'float'})


TopologyChangedData = TypedDict('TopologyChangedData', {'change': 'TopologyChange', 'object_id': 'int'})


ObjectCreatedData = TypedDict('ObjectCreatedData', {'id': 'int'})


SceneImportedData = TypedDict('SceneImportedData', {'object_ids': 'list[int]'})


ChangedData = TypedDict('ChangedData', {'ids': 'list[int]'})


TransformsFrozenDataRequired = TypedDict('TransformsFrozenDataRequired', {'animation_baked': 'bool', 'object_id': 'int'})

class TransformsFrozenData(TransformsFrozenDataRequired, total=False):
    modifier_id: "Union['int', 'None']"


TransformsResetData = TypedDict('TransformsResetData', {'animation_cleared': 'bool', 'object_id': 'int'})


TransformChannelsFrozenData = TypedDict('TransformChannelsFrozenData', {'animation_baked': 'bool', 'channels': 'TransformChannels', 'modifier_ids': 'list[int]', 'object_id': 'int'})


TransformChannelsResetData = TypedDict('TransformChannelsResetData', {'animation_cleared': 'bool', 'channels': 'TransformChannels', 'object_id': 'int'})


GeometryChangedData = TypedDict('GeometryChangedData', {'face_ids': 'list[int]', 'object_id': 'int', 'pivot': 'list[float]', 'vertex_ids': 'list[int]'})


BevelAppliedData = TypedDict('BevelAppliedData', {'change': 'TopologyChange', 'clamped': 'bool', 'effective_width': 'float', 'object_id': 'int', 'requested_width': 'float'})


UvSetChangedData = TypedDict('UvSetChangedData', {'name': 'str', 'object_id': 'int', 'removed': 'bool'})


ModifierChangedData = TypedDict('ModifierChangedData', {'modifier_id': 'int', 'object_id': 'int'})


ModifierAppliedData = TypedDict('ModifierAppliedData', {'applied_ids': 'list[int]', 'mesh': 'MeshStats', 'object_id': 'int'})


MaterialCreatedData = TypedDict('MaterialCreatedData', {'name': 'str'})


MaterialChangedData = TypedDict('MaterialChangedData', {'name': 'str', 'object_ids': 'list[int]'})


AnimationChangedDataRequired = TypedDict('AnimationChangedDataRequired', {'object_id': 'int'})

class AnimationChangedData(AnimationChangedDataRequired, total=False):
    shape_key_id: "Union['int', 'None']"


PropertyAnimationChangedData = TypedDict('PropertyAnimationChangedData', {'keyframe_count': 'int', 'target': 'PropertyTarget'})


AnimationLibraryChangedDataRequired = TypedDict('AnimationLibraryChangedDataRequired', {})

class AnimationLibraryChangedData(AnimationLibraryChangedDataRequired, total=False):
    action: "Union['str', 'None']"
    clip: "Union['str', 'None']"


class _Unset:
    pass


_UNSET = _Unset()


class Commands:
    """Complete generated command API; returns typed result data.

    Omitted optional arguments use the Rust defaults. Calls preserve the same
    revision, validation, undo/redo, and live-editor draft guards as Client.batch.
    """

    def __init__(self, client: Client):
        self._client = client

    def mesh_detach_faces(self, *, face_ids: list[int], name: str, object_id: int, copy: bool | _Unset = _UNSET) -> ObjectDetachedData:
        """Move or copy selected source faces into a new object, retaining attributes and compatible animation. Version 1. See docs/MODELING_OBJECT_COMBINE.md."""
        args: dict[str, Any] = {'face_ids': face_ids, 'name': name, 'object_id': object_id}
        if copy is not _UNSET:
            args['copy'] = copy
        return cast(ObjectDetachedData, self._client.command('mesh.detach_faces', **args))

    def scene_attach_objects(self, *, object_ids: list[int], target_object_id: int, bake_evaluated: bool | _Unset = _UNSET, evaluation_target: EvaluationTarget | _Unset = _UNSET) -> ObjectsAttachedData:
        """Attach explicit source objects into a target, remapping components and preserving current-frame placement. Version 1. See docs/MODELING_OBJECT_COMBINE.md."""
        args: dict[str, Any] = {'object_ids': object_ids, 'target_object_id': target_object_id}
        if bake_evaluated is not _UNSET:
            args['bake_evaluated'] = bake_evaluated
        if evaluation_target is not _UNSET:
            args['evaluation_target'] = evaluation_target
        return cast(ObjectsAttachedData, self._client.command('scene.attach_objects', **args))

    def mesh_boolean_union_disjoint(self, *, operand_object_id: int, target_object_id: int) -> BooleanUnionAppliedData:
        """Create a conservative disconnected union of two separated closed solids. Version 1. See docs/acceptance/BOOLEAN_API_PARITY_PLAN.md."""
        args: dict[str, Any] = {'operand_object_id': operand_object_id, 'target_object_id': target_object_id}
        return cast(BooleanUnionAppliedData, self._client.command('mesh.boolean_union_disjoint', **args))

    def mesh_boolean_boxes(self, *, operand_object_id: int, operation: BooleanBoxOperation, target_object_id: int) -> BooleanBoxesAppliedData:
        """Apply union, intersection, or ordered difference to two axis-aligned box solids. Version 1. See docs/MODELING_BOOLEAN_BOXES.md."""
        args: dict[str, Any] = {'operand_object_id': operand_object_id, 'operation': operation, 'target_object_id': target_object_id}
        return cast(BooleanBoxesAppliedData, self._client.command('mesh.boolean_boxes', **args))

    def mesh_dissolve_edges(self, *, edges: list[EdgeRef], object_id: int) -> TopologyChangedData:
        """Dissolve explicit interior edges into compatible planar face regions. Version 1. See docs/MODELING_DISSOLVE.md."""
        args: dict[str, Any] = {'edges': edges, 'object_id': object_id}
        return cast(TopologyChangedData, self._client.command('mesh.dissolve_edges', **args))

    def mesh_dissolve_vertices(self, *, object_id: int, vertex_ids: list[int]) -> TopologyChangedData:
        """Dissolve explicit vertices and their complete planar face fans. Version 1. See docs/MODELING_DISSOLVE.md."""
        args: dict[str, Any] = {'object_id': object_id, 'vertex_ids': vertex_ids}
        return cast(TopologyChangedData, self._client.command('mesh.dissolve_vertices', **args))

    def mesh_fill_holes(self, *, edges: list[EdgeRef], object_id: int, material_slot: Union['int', 'None'] | _Unset = _UNSET, triangulate: bool | _Unset = _UNSET) -> TopologyChangedData:
        """Cap selected planar boundary loops, triangulating concave caps. Version 1. See docs/MODELING_TOPOLOGY.md."""
        args: dict[str, Any] = {'edges': edges, 'object_id': object_id}
        if material_slot is not _UNSET:
            args['material_slot'] = material_slot
        if triangulate is not _UNSET:
            args['triangulate'] = triangulate
        return cast(TopologyChangedData, self._client.command('mesh.fill_holes', **args))

    def mesh_triangulate_faces(self, *, face_ids: list[int], object_id: int) -> TopologyChangedData:
        """Triangulate explicit source faces while preserving corner attributes. Version 1. See docs/MODELING_TOPOLOGY.md."""
        args: dict[str, Any] = {'face_ids': face_ids, 'object_id': object_id}
        return cast(TopologyChangedData, self._client.command('mesh.triangulate_faces', **args))

    def mesh_quadrangulate_faces(self, *, face_ids: list[int], object_id: int) -> TopologyChangedData:
        """Pair compatible selected triangles into convex planar quads deterministically. Version 1. See docs/MODELING_QUADRANGULATE.md."""
        args: dict[str, Any] = {'face_ids': face_ids, 'object_id': object_id}
        return cast(TopologyChangedData, self._client.command('mesh.quadrangulate_faces', **args))

    def mesh_knife(self, *, cuts: list[KnifeCut], object_id: int) -> TopologyChangedData:
        """Cut explicit source faces between vertices or fractional edge points, sharing intersections and splitting incident neighbors safely. Version 1. See docs/MODELING_KNIFE.md."""
        args: dict[str, Any] = {'cuts': cuts, 'object_id': object_id}
        return cast(TopologyChangedData, self._client.command('mesh.knife', **args))

    def scene_create_cube(self, *, name: str, size: float) -> ObjectCreatedData:
        """Create a cube primitive. Version 1. See docs/AGENT_API.md#python."""
        args: dict[str, Any] = {'name': name, 'size': size}
        return cast(ObjectCreatedData, self._client.command('scene.create_cube', **args))

    def scene_create_plane(self, *, length: float, name: str, width: float, segments_x: int | _Unset = _UNSET, segments_y: int | _Unset = _UNSET) -> ObjectCreatedData:
        """Create a centered XY plane primitive. Version 1. See docs/MODELING_PRIMITIVES.md."""
        args: dict[str, Any] = {'length': length, 'name': name, 'width': width}
        if segments_x is not _UNSET:
            args['segments_x'] = segments_x
        if segments_y is not _UNSET:
            args['segments_y'] = segments_y
        return cast(ObjectCreatedData, self._client.command('scene.create_plane', **args))

    def scene_create_cylinder(self, *, depth: float, name: str, radius: float, capped: bool | _Unset = _UNSET, height_segments: int | _Unset = _UNSET, segments: int | _Unset = _UNSET) -> ObjectCreatedData:
        """Create a centered Z-up cylinder primitive. Version 1. See docs/MODELING_PRIMITIVES.md."""
        args: dict[str, Any] = {'depth': depth, 'name': name, 'radius': radius}
        if capped is not _UNSET:
            args['capped'] = capped
        if height_segments is not _UNSET:
            args['height_segments'] = height_segments
        if segments is not _UNSET:
            args['segments'] = segments
        return cast(ObjectCreatedData, self._client.command('scene.create_cylinder', **args))

    def scene_create_uv_sphere(self, *, name: str, radius: float, rings: int | _Unset = _UNSET, segments: int | _Unset = _UNSET) -> ObjectCreatedData:
        """Create a centered UV sphere primitive. Version 1. See docs/MODELING_PRIMITIVES.md."""
        args: dict[str, Any] = {'name': name, 'radius': radius}
        if rings is not _UNSET:
            args['rings'] = rings
        if segments is not _UNSET:
            args['segments'] = segments
        return cast(ObjectCreatedData, self._client.command('scene.create_uv_sphere', **args))

    def scene_import_data(self, *, data: ImportedGltf) -> SceneImportedData:
        """Append resolved interchange scene data in one replayable transaction. Version 1. See docs/INTERCHANGE.md."""
        args: dict[str, Any] = {'data': data}
        return cast(SceneImportedData, self._client.command('scene.import_data', **args))

    def scene_select_object(self, *, id: int) -> ChangedData:
        """Select one object by stable ID. Version 1. See docs/AGENT_API.md#python."""
        args: dict[str, Any] = {'id': id}
        return cast(ChangedData, self._client.command('scene.select_object', **args))

    def scene_select_objects(self, *, object_ids: list[int], operation: ObjectSelectionOperation, active_object: Union['int', 'None'] | _Unset = _UNSET) -> ChangedData:
        """Select multiple objects with deterministic replace, add, or subtract semantics. Version 1. See docs/MODELING_SELECTION_MULTI_OBJECT.md."""
        args: dict[str, Any] = {'object_ids': object_ids, 'operation': operation}
        if active_object is not _UNSET:
            args['active_object'] = active_object
        return cast(ChangedData, self._client.command('scene.select_objects', **args))

    def scene_clear_selection(self) -> ChangedData:
        """Clear the current selection. Version 1. See docs/AGENT_API.md#python."""
        args: dict[str, Any] = {}
        return cast(ChangedData, self._client.command('scene.clear_selection', **args))

    def selection_modify_components(self, *, mode: ComponentSelectionMode, object_id: int, operation: SelectionOperation, seeds: ComponentTargets | _Unset = _UNSET) -> ChangedData:
        """Select all, none, invert, grow, shrink, linked, boundary loops, edge loops or quad rings from explicit source seeds. Version 1. See docs/MODELING_SELECTION.md."""
        args: dict[str, Any] = {'mode': mode, 'object_id': object_id, 'operation': operation}
        if seeds is not _UNSET:
            args['seeds'] = seeds
        return cast(ChangedData, self._client.command('selection.modify_components', **args))

    def selection_shortest_path(self, *, endpoints: ShortestPathEndpoints, object_id: int) -> ChangedData:
        """Select the deterministic shortest source-topology path between two vertices or two edges. Version 1. See docs/MODELING_SELECTION_SHORTEST_PATH.md."""
        args: dict[str, Any] = {'endpoints': endpoints, 'object_id': object_id}
        return cast(ChangedData, self._client.command('selection.shortest_path', **args))

    def selection_save_set(self, *, name: str) -> ChangedData:
        """Save the current source component selection under a name. Version 1. See docs/MODELING_SELECTION_SETS.md."""
        args: dict[str, Any] = {'name': name}
        return cast(ChangedData, self._client.command('selection.save_set', **args))

    def selection_apply_set(self, *, name: str) -> ChangedData:
        """Apply a named source component selection. Version 1. See docs/MODELING_SELECTION_SETS.md."""
        args: dict[str, Any] = {'name': name}
        return cast(ChangedData, self._client.command('selection.apply_set', **args))

    def selection_delete_set(self, *, name: str) -> ChangedData:
        """Delete a named source component selection. Version 1. See docs/MODELING_SELECTION_SETS.md."""
        args: dict[str, Any] = {'name': name}
        return cast(ChangedData, self._client.command('selection.delete_set', **args))

    def mesh_select_vertices(self, *, object_id: int, vertex_ids: list[int]) -> ChangedData:
        """Persist a source vertex selection. Version 1. See docs/MODELING_DELETE.md."""
        args: dict[str, Any] = {'object_id': object_id, 'vertex_ids': vertex_ids}
        return cast(ChangedData, self._client.command('mesh.select_vertices', **args))

    def mesh_select_faces(self, *, face_ids: list[int], object_id: int) -> ChangedData:
        """Persist a source face selection. Version 1. See docs/MODELING_LOOP_CUT.md."""
        args: dict[str, Any] = {'face_ids': face_ids, 'object_id': object_id}
        return cast(ChangedData, self._client.command('mesh.select_faces', **args))

    def mesh_select_edges(self, *, edges: list[EdgeRef], object_id: int) -> ChangedData:
        """Persist canonical source edge references. Version 1. See docs/MODELING_LOOP_CUT.md."""
        args: dict[str, Any] = {'edges': edges, 'object_id': object_id}
        return cast(ChangedData, self._client.command('mesh.select_edges', **args))

    def scene_transform(self, *, object_id: int, transform: Transform) -> ChangedData:
        """Set an object's base transform. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'object_id': object_id, 'transform': transform}
        return cast(ChangedData, self._client.command('scene.transform', **args))

    def scene_transform_objects(self, *, updates: list[ObjectTransformUpdate]) -> ChangedData:
        """Set multiple selected objects' base transforms atomically. Version 1. See docs/MODELING_TRANSFORMS.md."""
        args: dict[str, Any] = {'updates': updates}
        return cast(ChangedData, self._client.command('scene.transform_objects', **args))

    def scene_set_origin(self, *, object_id: int, pivot: list[float]) -> ChangedData:
        """Move an object's local origin to an explicit mesh-local pivot while preserving world-space geometry. Version 1. See docs/MODELING_TRANSFORMS.md."""
        args: dict[str, Any] = {'object_id': object_id, 'pivot': pivot}
        return cast(ChangedData, self._client.command('scene.set_origin', **args))

    def scene_freeze_transforms(self, *, object_id: int, bake_animation: bool | _Unset = _UNSET) -> TransformsFrozenData:
        """Freeze the current object pose into a final non-destructive Transform modifier. Version 1. See docs/TRANSFORM_FREEZE_RESET.md."""
        args: dict[str, Any] = {'object_id': object_id}
        if bake_animation is not _UNSET:
            args['bake_animation'] = bake_animation
        return cast(TransformsFrozenData, self._client.command('scene.freeze_transforms', **args))

    def scene_reset_transforms(self, *, object_id: int, clear_animation: bool | _Unset = _UNSET) -> TransformsResetData:
        """Reset an object's base transform to identity without changing its source or modifier stack. Version 1. See docs/TRANSFORM_FREEZE_RESET.md."""
        args: dict[str, Any] = {'object_id': object_id}
        if clear_animation is not _UNSET:
            args['clear_animation'] = clear_animation
        return cast(TransformsResetData, self._client.command('scene.reset_transforms', **args))

    def scene_freeze_transform_channels(self, *, channels: TransformChannels, object_id: int, bake_animation: bool | _Unset = _UNSET) -> TransformChannelsFrozenData:
        """Freeze selected translation, rotation or scale channels while preserving the current world pose. Version 1. See docs/TRANSFORM_FREEZE_RESET.md."""
        args: dict[str, Any] = {'channels': channels, 'object_id': object_id}
        if bake_animation is not _UNSET:
            args['bake_animation'] = bake_animation
        return cast(TransformChannelsFrozenData, self._client.command('scene.freeze_transform_channels', **args))

    def scene_reset_transform_channels(self, *, channels: TransformChannels, object_id: int, clear_animation: bool | _Unset = _UNSET) -> TransformChannelsResetData:
        """Reset selected translation, rotation or scale channels to identity while retaining other sampled channels. Version 1. See docs/TRANSFORM_FREEZE_RESET.md."""
        args: dict[str, Any] = {'channels': channels, 'object_id': object_id}
        if clear_animation is not _UNSET:
            args['clear_animation'] = clear_animation
        return cast(TransformChannelsResetData, self._client.command('scene.reset_transform_channels', **args))

    def mesh_transform_components(self, *, object_id: int, targets: ComponentTargets, transform: Transform, pivot: Union['list[float]', 'None'] | _Unset = _UNSET, space: TransformSpace | _Unset = _UNSET) -> GeometryChangedData:
        """Move, rotate or scale explicit source components without changing topology. Version 1. See docs/MODELING_TRANSFORMS.md."""
        args: dict[str, Any] = {'object_id': object_id, 'targets': targets, 'transform': transform}
        if pivot is not _UNSET:
            args['pivot'] = pivot
        if space is not _UNSET:
            args['space'] = space
        return cast(GeometryChangedData, self._client.command('mesh.transform_components', **args))

    def mesh_slide_edges(self, *, edges: list[EdgeRef], factor: float, object_id: int) -> GeometryChangedData:
        """Slide existing edge loops along adjacent quad rails without changing topology. Version 1. See docs/MODELING_EDGE_SLIDE.md."""
        args: dict[str, Any] = {'edges': edges, 'factor': factor, 'object_id': object_id}
        return cast(GeometryChangedData, self._client.command('mesh.slide_edges', **args))

    def mesh_merge_vertices(self, *, distance: float, object_id: int, vertex_ids: list[int]) -> TopologyChangedData:
        """Merge selected source vertices within a distance. Version 1. See docs/MODELING_DELETE.md."""
        args: dict[str, Any] = {'distance': distance, 'object_id': object_id, 'vertex_ids': vertex_ids}
        return cast(TopologyChangedData, self._client.command('mesh.merge_vertices', **args))

    def scene_delete(self, *, object_id: int) -> ChangedData:
        """Delete an object. Version 1. See docs/AGENT_API.md#python."""
        args: dict[str, Any] = {'object_id': object_id}
        return cast(ChangedData, self._client.command('scene.delete', **args))

    def scene_duplicate(self, *, object_id: int) -> ObjectCreatedData:
        """Duplicate an object and its source data. Version 1. See docs/AGENT_API.md#python."""
        args: dict[str, Any] = {'object_id': object_id}
        return cast(ObjectCreatedData, self._client.command('scene.duplicate', **args))

    def scene_hide(self, *, hidden: bool, object_id: int) -> ChangedData:
        """Set object visibility. Version 1. See docs/AGENT_API.md#python."""
        args: dict[str, Any] = {'hidden': hidden, 'object_id': object_id}
        return cast(ChangedData, self._client.command('scene.hide', **args))

    def scene_rename(self, *, name: str, object_id: int) -> ChangedData:
        """Rename an object. Version 1. See docs/AGENT_API.md#python."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id}
        return cast(ChangedData, self._client.command('scene.rename', **args))

    def mesh_extrude(self, *, distance: float, face_ids: list[int], object_id: int) -> TopologyChangedData:
        """Extrude a selected face region. Version 1. See docs/MODELING_LOOP_CUT.md."""
        args: dict[str, Any] = {'distance': distance, 'face_ids': face_ids, 'object_id': object_id}
        return cast(TopologyChangedData, self._client.command('mesh.extrude', **args))

    def mesh_extrude_options(self, *, distance: float, face_ids: list[int], object_id: int, direction: Union['list[float]', 'None'] | _Unset = _UNSET, individual: bool | _Unset = _UNSET) -> TopologyChangedData:
        """Extrude selected faces with region, individual, normal, or explicit-direction behavior. Version 1. See docs/MODELING_EXTRUDE_INSET.md."""
        args: dict[str, Any] = {'distance': distance, 'face_ids': face_ids, 'object_id': object_id}
        if direction is not _UNSET:
            args['direction'] = direction
        if individual is not _UNSET:
            args['individual'] = individual
        return cast(TopologyChangedData, self._client.command('mesh.extrude_options', **args))

    def mesh_extrude_to_target(self, *, face_id: int, object_id: int, target: list[float]) -> TopologyChangedData:
        """Extrude exactly one planar face toward an object-local target point along its normal. Version 1. See docs/MODELING_EXTRUDE_TO_TARGET.md."""
        args: dict[str, Any] = {'face_id': face_id, 'object_id': object_id, 'target': target}
        return cast(TopologyChangedData, self._client.command('mesh.extrude_to_target', **args))

    def mesh_flip_normals(self, *, face_ids: list[int], object_id: int) -> GeometryChangedData:
        """Reverse the winding and derived normal direction of selected source faces. Version 1. See docs/MODELING_NORMALS.md."""
        args: dict[str, Any] = {'face_ids': face_ids, 'object_id': object_id}
        return cast(GeometryChangedData, self._client.command('mesh.flip_normals', **args))

    def mesh_recalculate_normals(self, *, object_id: int) -> GeometryChangedData:
        """Recompute authored per-corner normals from the current source topology. Version 1. See docs/MODELING_NORMALS.md."""
        args: dict[str, Any] = {'object_id': object_id}
        return cast(GeometryChangedData, self._client.command('mesh.recalculate_normals', **args))

    def mesh_align_normals(self, *, face_ids: list[int], object_id: int, reference_face_id: int) -> GeometryChangedData:
        """Align selected source face normals to an explicit reference face. Version 1. See docs/MODELING_NORMALS.md."""
        args: dict[str, Any] = {'face_ids': face_ids, 'object_id': object_id, 'reference_face_id': reference_face_id}
        return cast(GeometryChangedData, self._client.command('mesh.align_normals', **args))

    def mesh_mirror(self, *, axis: MirrorAxis, object_id: int, bisect: bool | _Unset = _UNSET, clipping: bool | _Unset = _UNSET, merge: bool | _Unset = _UNSET, merge_distance: float | _Unset = _UNSET) -> TopologyChangedData:
        """Destructively mirror the source mesh across an object-local axis. Version 1. See docs/MODELING_MIRROR.md."""
        args: dict[str, Any] = {'axis': axis, 'object_id': object_id}
        if bisect is not _UNSET:
            args['bisect'] = bisect
        if clipping is not _UNSET:
            args['clipping'] = clipping
        if merge is not _UNSET:
            args['merge'] = merge
        if merge_distance is not _UNSET:
            args['merge_distance'] = merge_distance
        return cast(TopologyChangedData, self._client.command('mesh.mirror', **args))

    def mesh_inset(self, *, amount: float, face_ids: list[int], object_id: int) -> TopologyChangedData:
        """Inset selected convex faces by distance. Version 1. See docs/AGENT_API.md#python."""
        args: dict[str, Any] = {'amount': amount, 'face_ids': face_ids, 'object_id': object_id}
        return cast(TopologyChangedData, self._client.command('mesh.inset', **args))

    def mesh_inset_options(self, *, amount: float, face_ids: list[int], object_id: int, individual: bool | _Unset = _UNSET, percentage: bool | _Unset = _UNSET) -> TopologyChangedData:
        """Inset selected convex faces by distance or percentage, optionally as individual faces. Version 1. See docs/MODELING_EXTRUDE_INSET.md."""
        args: dict[str, Any] = {'amount': amount, 'face_ids': face_ids, 'object_id': object_id}
        if individual is not _UNSET:
            args['individual'] = individual
        if percentage is not _UNSET:
            args['percentage'] = percentage
        return cast(TopologyChangedData, self._client.command('mesh.inset_options', **args))

    def mesh_delete_faces(self, *, face_ids: list[int], object_id: int) -> TopologyChangedData:
        """Delete selected faces and clean unused topology. Version 1. See docs/MODELING_DELETE.md."""
        args: dict[str, Any] = {'face_ids': face_ids, 'object_id': object_id}
        return cast(TopologyChangedData, self._client.command('mesh.delete_faces', **args))

    def mesh_delete_edges(self, *, edges: list[EdgeRef], object_id: int) -> TopologyChangedData:
        """Delete edges and their incident faces. Version 1. See docs/MODELING_DELETE.md."""
        args: dict[str, Any] = {'edges': edges, 'object_id': object_id}
        return cast(TopologyChangedData, self._client.command('mesh.delete_edges', **args))

    def mesh_delete_vertices(self, *, object_id: int, vertex_ids: list[int]) -> TopologyChangedData:
        """Delete vertices and incident topology. Version 1. See docs/MODELING_DELETE.md."""
        args: dict[str, Any] = {'object_id': object_id, 'vertex_ids': vertex_ids}
        return cast(TopologyChangedData, self._client.command('mesh.delete_vertices', **args))

    def mesh_loop_cut(self, *, edge: EdgeRef, object_id: int, position: float) -> TopologyChangedData:
        """Insert one cut through a quad strip or ring. Version 1. See docs/MODELING_LOOP_CUT.md."""
        args: dict[str, Any] = {'edge': edge, 'object_id': object_id, 'position': position}
        return cast(TopologyChangedData, self._client.command('mesh.loop_cut', **args))

    def mesh_loop_cut_multiple(self, *, count: int, edge: EdgeRef, object_id: int, slide: float) -> TopologyChangedData:
        """Insert multiple evenly spaced cuts through a quad strip or ring. Version 1. See docs/MODELING_LOOP_CUT.md."""
        args: dict[str, Any] = {'count': count, 'edge': edge, 'object_id': object_id, 'slide': slide}
        return cast(TopologyChangedData, self._client.command('mesh.loop_cut_multiple', **args))

    def mesh_loop_cut_offset(self, *, count: int, edge: EdgeRef, object_id: int, offset: float) -> TopologyChangedData:
        """Insert evenly spaced cuts with a signed absolute distance offset. Version 1. See docs/MODELING_LOOP_CUT.md."""
        args: dict[str, Any] = {'count': count, 'edge': edge, 'object_id': object_id, 'offset': offset}
        return cast(TopologyChangedData, self._client.command('mesh.loop_cut_offset', **args))

    def mesh_bridge_edge_loops(self, *, edges: list[EdgeRef], object_id: int, spans: int, taper: float, twist: int) -> TopologyChangedData:
        """Join two closed boundary loops with twist, spans and middle-ring taper. Version 1. See docs/MODELING_BRIDGE.md."""
        args: dict[str, Any] = {'edges': edges, 'object_id': object_id, 'spans': spans, 'taper': taper, 'twist': twist}
        return cast(TopologyChangedData, self._client.command('mesh.bridge_edge_loops', **args))

    def mesh_connect_boundary_edges(self, *, edges: list[EdgeRef], object_id: int) -> TopologyChangedData:
        """Connect exactly two selected boundary edges with one planar quad. Version 1. See docs/MODELING_CONNECT.md."""
        args: dict[str, Any] = {'edges': edges, 'object_id': object_id}
        return cast(TopologyChangedData, self._client.command('mesh.connect_boundary_edges', **args))

    def mesh_connect_edges(self, *, edges: list[EdgeRef], object_id: int, segments: int | _Unset = _UNSET, slide: float | _Unset = _UNSET) -> TopologyChangedData:
        """Split explicitly selected source edges and connect across faces containing two selected edges. Version 1. See docs/MODELING_CONNECT.md."""
        args: dict[str, Any] = {'edges': edges, 'object_id': object_id}
        if segments is not _UNSET:
            args['segments'] = segments
        if slide is not _UNSET:
            args['slide'] = slide
        return cast(TopologyChangedData, self._client.command('mesh.connect_edges', **args))

    def mesh_bevel(self, *, object_id: int, profile: float, segments: int, width: float) -> TopologyChangedData:
        """Bevel all source edges. Version 1. See docs/MODELING_BEVEL.md."""
        args: dict[str, Any] = {'object_id': object_id, 'profile': profile, 'segments': segments, 'width': width}
        return cast(TopologyChangedData, self._client.command('mesh.bevel', **args))

    def mesh_bevel_edges(self, *, edges: list[EdgeRef], object_id: int, profile: float, segments: int, width: float) -> TopologyChangedData:
        """Bevel selected convex source edges. Version 1. See docs/MODELING_BEVEL.md."""
        args: dict[str, Any] = {'edges': edges, 'object_id': object_id, 'profile': profile, 'segments': segments, 'width': width}
        return cast(TopologyChangedData, self._client.command('mesh.bevel_edges', **args))

    def mesh_bevel_options(self, *, object_id: int, profile: float, segments: int, width: float, clamp_overlap: bool | _Unset = _UNSET, miter: MiterMode | _Unset = _UNSET, profile_curve: Union['list[list[float]]', 'None'] | _Unset = _UNSET) -> BevelAppliedData:
        """Bevel all source edges with miter, width clamping and optional sampled profile. Version 1. See docs/MODELING_BEVEL.md."""
        args: dict[str, Any] = {'object_id': object_id, 'profile': profile, 'segments': segments, 'width': width}
        if clamp_overlap is not _UNSET:
            args['clamp_overlap'] = clamp_overlap
        if miter is not _UNSET:
            args['miter'] = miter
        if profile_curve is not _UNSET:
            args['profile_curve'] = profile_curve
        return cast(BevelAppliedData, self._client.command('mesh.bevel_options', **args))

    def mesh_bevel_edges_options(self, *, edges: list[EdgeRef], object_id: int, profile: float, segments: int, width: float, clamp_overlap: bool | _Unset = _UNSET, miter: MiterMode | _Unset = _UNSET, profile_curve: Union['list[list[float]]', 'None'] | _Unset = _UNSET) -> BevelAppliedData:
        """Bevel selected source edges with miter, width clamping and optional sampled profile. Version 1. See docs/MODELING_BEVEL.md."""
        args: dict[str, Any] = {'edges': edges, 'object_id': object_id, 'profile': profile, 'segments': segments, 'width': width}
        if clamp_overlap is not _UNSET:
            args['clamp_overlap'] = clamp_overlap
        if miter is not _UNSET:
            args['miter'] = miter
        if profile_curve is not _UNSET:
            args['profile_curve'] = profile_curve
        return cast(BevelAppliedData, self._client.command('mesh.bevel_edges_options', **args))

    def mesh_roll_boundary_edge(self, *, edge: EdgeRef, object_id: int, radius: float, segments: int, side: RolledRimSide) -> TopologyChangedData:
        """Extend a free sheet edge into an open quarter-round rim; select its new outer edge. Version 1. See docs/MODELING_BEVEL_BOUNDARY.md."""
        args: dict[str, Any] = {'edge': edge, 'object_id': object_id, 'radius': radius, 'segments': segments, 'side': side}
        return cast(TopologyChangedData, self._client.command('mesh.roll_boundary_edge', **args))

    def mesh_bevel_edges_open(self, *, edges: list[EdgeRef], object_id: int, profile: float, segments: int, width: float, clamp_overlap: bool | _Unset = _UNSET, miter: MiterMode | _Unset = _UNSET, profile_curve: Union['list[list[float]]', 'None'] | _Unset = _UNSET) -> BevelAppliedData:
        """Bevel selected two-face convex edges while preserving existing open borders. Version 1. See docs/MODELING_BEVEL_BOUNDARY.md."""
        args: dict[str, Any] = {'edges': edges, 'object_id': object_id, 'profile': profile, 'segments': segments, 'width': width}
        if clamp_overlap is not _UNSET:
            args['clamp_overlap'] = clamp_overlap
        if miter is not _UNSET:
            args['miter'] = miter
        if profile_curve is not _UNSET:
            args['profile_curve'] = profile_curve
        return cast(BevelAppliedData, self._client.command('mesh.bevel_edges_open', **args))

    def mesh_bevel_boundary_vertices(self, *, object_id: int, profile: float, segments: int, vertex_ids: list[int], width: float, clamp_overlap: bool | _Unset = _UNSET, profile_curve: Union['list[list[float]]', 'None'] | _Unset = _UNSET) -> BevelAppliedData:
        """Chamfer or round selected convex planar boundary corners within the surface. Version 1. See docs/MODELING_BEVEL_BOUNDARY.md."""
        args: dict[str, Any] = {'object_id': object_id, 'profile': profile, 'segments': segments, 'vertex_ids': vertex_ids, 'width': width}
        if clamp_overlap is not _UNSET:
            args['clamp_overlap'] = clamp_overlap
        if profile_curve is not _UNSET:
            args['profile_curve'] = profile_curve
        return cast(BevelAppliedData, self._client.command('mesh.bevel_boundary_vertices', **args))

    def mesh_bevel_vertices(self, *, object_id: int, profile: float, segments: int, vertex_ids: list[int], width: float) -> TopologyChangedData:
        """Bevel selected convex source vertices. Version 1. See docs/MODELING_BEVEL.md."""
        args: dict[str, Any] = {'object_id': object_id, 'profile': profile, 'segments': segments, 'vertex_ids': vertex_ids, 'width': width}
        return cast(TopologyChangedData, self._client.command('mesh.bevel_vertices', **args))

    def mesh_uv_box_project(self, *, object_id: int, tiles_per_meter: float) -> ChangedData:
        """Create deterministic box-projected UV0 corners. Version 1. See docs/TEXTURES_UV.md."""
        args: dict[str, Any] = {'object_id': object_id, 'tiles_per_meter': tiles_per_meter}
        return cast(ChangedData, self._client.command('mesh.uv_box_project', **args))

    def mesh_uv_set(self, *, faces: list[FaceUv], object_id: int) -> ChangedData:
        """Replace explicit UV0 face corners. Version 1. See docs/TEXTURES_UV.md."""
        args: dict[str, Any] = {'faces': faces, 'object_id': object_id}
        return cast(ChangedData, self._client.command('mesh.uv_set', **args))

    def mesh_uv_transform(self, *, object_id: int, face_ids: list[int] | _Unset = _UNSET, pivot: list[float] | _Unset = _UNSET, rotation_degrees: float | _Unset = _UNSET, scale: list[float] | _Unset = _UNSET, translation: list[float] | _Unset = _UNSET) -> ChangedData:
        """Translate, rotate and scale existing UV0 corners around a pivot. Version 1. See docs/TEXTURES_UV.md."""
        args: dict[str, Any] = {'object_id': object_id}
        if face_ids is not _UNSET:
            args['face_ids'] = face_ids
        if pivot is not _UNSET:
            args['pivot'] = pivot
        if rotation_degrees is not _UNSET:
            args['rotation_degrees'] = rotation_degrees
        if scale is not _UNSET:
            args['scale'] = scale
        if translation is not _UNSET:
            args['translation'] = translation
        return cast(ChangedData, self._client.command('mesh.uv_transform', **args))

    def mesh_uv_pack_grid(self, *, object_id: int, face_ids: list[int] | _Unset = _UNSET, padding: float | _Unset = _UNSET) -> ChangedData:
        """Pack existing UV0 faces into a deterministic, aspect-preserving grid. Version 1. See docs/TEXTURES_UV_FULL.md."""
        args: dict[str, Any] = {'object_id': object_id}
        if face_ids is not _UNSET:
            args['face_ids'] = face_ids
        if padding is not _UNSET:
            args['padding'] = padding
        return cast(ChangedData, self._client.command('mesh.uv_pack_grid', **args))

    def mesh_uv_pack_islands(self, *, object_id: int, face_ids: list[int] | _Unset = _UNSET, padding: float | _Unset = _UNSET) -> ChangedData:
        """Pack complete connected UV0 islands as uniformly scaled units in a deterministic grid. Version 1. See docs/TEXTURES_UV_FULL.md."""
        args: dict[str, Any] = {'object_id': object_id}
        if face_ids is not _UNSET:
            args['face_ids'] = face_ids
        if padding is not _UNSET:
            args['padding'] = padding
        return cast(ChangedData, self._client.command('mesh.uv_pack_islands', **args))

    def mesh_uv_unwrap_conformal(self, *, object_id: int, face_ids: list[int] | _Unset = _UNSET) -> ChangedData:
        """Conformally flatten complete open disk UV0 charts with a deterministic LSCM solver. Version 1. See docs/TEXTURES_UV_FULL.md."""
        args: dict[str, Any] = {'object_id': object_id}
        if face_ids is not _UNSET:
            args['face_ids'] = face_ids
        return cast(ChangedData, self._client.command('mesh.uv_unwrap_conformal', **args))

    def mesh_uv_clear(self, *, object_id: int) -> ChangedData:
        """Clear UV0 data. Version 1. See docs/TEXTURES_UV.md."""
        args: dict[str, Any] = {'object_id': object_id}
        return cast(ChangedData, self._client.command('mesh.uv_clear', **args))

    def mesh_named_uv_set(self, *, faces: list[FaceUv], name: str, object_id: int) -> UvSetChangedData:
        """Create or replace an additional named UV set. Version 1. See docs/TEXTURES_UV_FULL.md."""
        args: dict[str, Any] = {'faces': faces, 'name': name, 'object_id': object_id}
        return cast(UvSetChangedData, self._client.command('mesh.named_uv_set', **args))

    def mesh_named_uv_clear(self, *, name: str, object_id: int) -> UvSetChangedData:
        """Remove an additional named UV set. Version 1. See docs/TEXTURES_UV_FULL.md."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id}
        return cast(UvSetChangedData, self._client.command('mesh.named_uv_clear', **args))

    def mesh_named_uv_transform(self, *, name: str, object_id: int, face_ids: list[int] | _Unset = _UNSET, pivot: list[float] | _Unset = _UNSET, rotation_degrees: float | _Unset = _UNSET, scale: list[float] | _Unset = _UNSET, translation: list[float] | _Unset = _UNSET) -> UvSetChangedData:
        """Translate, rotate and scale an additional named UV set. Version 1. See docs/TEXTURES_UV_FULL.md."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id}
        if face_ids is not _UNSET:
            args['face_ids'] = face_ids
        if pivot is not _UNSET:
            args['pivot'] = pivot
        if rotation_degrees is not _UNSET:
            args['rotation_degrees'] = rotation_degrees
        if scale is not _UNSET:
            args['scale'] = scale
        if translation is not _UNSET:
            args['translation'] = translation
        return cast(UvSetChangedData, self._client.command('mesh.named_uv_transform', **args))

    def modifier_add_bevel(self, *, name: str, object_id: int, profile: float, segments: int, width: float, edge_mask: list[EdgeRef] | _Unset = _UNSET, vertex_mask: list[int] | _Unset = _UNSET) -> ModifierChangedData:
        """Append a non-destructive Bevel modifier. Version 1. See docs/MODELING_BEVEL.md."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id, 'profile': profile, 'segments': segments, 'width': width}
        if edge_mask is not _UNSET:
            args['edge_mask'] = edge_mask
        if vertex_mask is not _UNSET:
            args['vertex_mask'] = vertex_mask
        return cast(ModifierChangedData, self._client.command('modifier.add_bevel', **args))

    def modifier_add_bevel_options(self, *, name: str, object_id: int, profile: float, segments: int, width: float, boundary_mode: BevelBoundaryMode | _Unset = _UNSET, clamp_overlap: bool | _Unset = _UNSET, edge_mask: list[EdgeRef] | _Unset = _UNSET, miter: MiterMode | _Unset = _UNSET, profile_curve: Union['list[list[float]]', 'None'] | _Unset = _UNSET, vertex_mask: list[int] | _Unset = _UNSET) -> ModifierChangedData:
        """Append a Bevel modifier with miter, width clamping and optional sampled profile. Version 1. See docs/MODELING_BEVEL.md."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id, 'profile': profile, 'segments': segments, 'width': width}
        if boundary_mode is not _UNSET:
            args['boundary_mode'] = boundary_mode
        if clamp_overlap is not _UNSET:
            args['clamp_overlap'] = clamp_overlap
        if edge_mask is not _UNSET:
            args['edge_mask'] = edge_mask
        if miter is not _UNSET:
            args['miter'] = miter
        if profile_curve is not _UNSET:
            args['profile_curve'] = profile_curve
        if vertex_mask is not _UNSET:
            args['vertex_mask'] = vertex_mask
        return cast(ModifierChangedData, self._client.command('modifier.add_bevel_options', **args))

    def modifier_add_mirror(self, *, axis: MirrorAxis, name: str, object_id: int, bisect: bool | _Unset = _UNSET, clipping: bool | _Unset = _UNSET, merge: bool | _Unset = _UNSET, merge_distance: float | _Unset = _UNSET) -> ModifierChangedData:
        """Append a non-destructive Mirror modifier. Version 1. See docs/MODELING_MODIFIERS.md."""
        args: dict[str, Any] = {'axis': axis, 'name': name, 'object_id': object_id}
        if bisect is not _UNSET:
            args['bisect'] = bisect
        if clipping is not _UNSET:
            args['clipping'] = clipping
        if merge is not _UNSET:
            args['merge'] = merge
        if merge_distance is not _UNSET:
            args['merge_distance'] = merge_distance
        return cast(ModifierChangedData, self._client.command('modifier.add_mirror', **args))

    def modifier_add_array(self, *, count: int, name: str, object_id: int, object_offset: Transform | _Unset = _UNSET, offset: list[float] | _Unset = _UNSET) -> ModifierChangedData:
        """Append a non-destructive linear Array modifier. Version 1. See docs/MODELING_MODIFIERS.md."""
        args: dict[str, Any] = {'count': count, 'name': name, 'object_id': object_id}
        if object_offset is not _UNSET:
            args['object_offset'] = object_offset
        if offset is not _UNSET:
            args['offset'] = offset
        return cast(ModifierChangedData, self._client.command('modifier.add_array', **args))

    def modifier_add_solidify(self, *, name: str, object_id: int, thickness: float, offset: float | _Unset = _UNSET) -> ModifierChangedData:
        """Append a non-destructive Solidify shell modifier. Version 1. See docs/MODELING_MODIFIERS.md."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id, 'thickness': thickness}
        if offset is not _UNSET:
            args['offset'] = offset
        return cast(ModifierChangedData, self._client.command('modifier.add_solidify', **args))

    def modifier_add_subdivision(self, *, name: str, object_id: int, levels: int | _Unset = _UNSET, render_levels: int | _Unset = _UNSET) -> ModifierChangedData:
        """Append a non-destructive Catmull-Clark subdivision modifier. Version 1. See docs/MODELING_MODIFIERS.md."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id}
        if levels is not _UNSET:
            args['levels'] = levels
        if render_levels is not _UNSET:
            args['render_levels'] = render_levels
        return cast(ModifierChangedData, self._client.command('modifier.add_subdivision', **args))

    def modifier_add_weighted_normal(self, *, name: str, object_id: int, strength: float | _Unset = _UNSET) -> ModifierChangedData:
        """Append an area-weighted normal modifier. Version 1. See docs/MODELING_MODIFIERS.md."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id}
        if strength is not _UNSET:
            args['strength'] = strength
        return cast(ModifierChangedData, self._client.command('modifier.add_weighted_normal', **args))

    def modifier_add_transform(self, *, name: str, object_id: int, transform: Transform) -> ModifierChangedData:
        """Append a topology-preserving Transform modifier with inverse-transpose normal handling. Version 1. See docs/TRANSFORM_FREEZE_RESET.md."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id, 'transform': transform}
        return cast(ModifierChangedData, self._client.command('modifier.add_transform', **args))

    def modifier_add_simple_deform(self, *, object_id: int, angle_degrees: float | _Unset = _UNSET, axis: SimpleDeformAxis | _Unset = _UNSET, factor: float | _Unset = _UNSET, falloff: float | _Unset = _UNSET, length: float | _Unset = _UNSET, limits: Union['list[float]', 'None'] | _Unset = _UNSET, mode: SimpleDeformMode | _Unset = _UNSET, name: str | _Unset = _UNSET, origin: list[float] | _Unset = _UNSET) -> ModifierChangedData:
        """Append an explicit object-local Bend, Twist, or Taper modifier. Version 1. See docs/SIMPLE_DEFORM.md."""
        args: dict[str, Any] = {'object_id': object_id}
        if angle_degrees is not _UNSET:
            args['angle_degrees'] = angle_degrees
        if axis is not _UNSET:
            args['axis'] = axis
        if factor is not _UNSET:
            args['factor'] = factor
        if falloff is not _UNSET:
            args['falloff'] = falloff
        if length is not _UNSET:
            args['length'] = length
        if limits is not _UNSET:
            args['limits'] = limits
        if mode is not _UNSET:
            args['mode'] = mode
        if name is not _UNSET:
            args['name'] = name
        if origin is not _UNSET:
            args['origin'] = origin
        return cast(ModifierChangedData, self._client.command('modifier.add_simple_deform', **args))

    def modifier_add_boolean(self, *, name: str, object_id: int, operand_object_id: int, operation: GeneralBooleanResultOperation, operand_material_slot: Union['int', 'None'] | _Unset = _UNSET) -> ModifierChangedData:
        """Append a live Boolean union, intersection or ordered difference modifier. Version 1. See docs/MODELING_BOOLEAN.md."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id, 'operand_object_id': operand_object_id, 'operation': operation}
        if operand_material_slot is not _UNSET:
            args['operand_material_slot'] = operand_material_slot
        return cast(ModifierChangedData, self._client.command('modifier.add_boolean', **args))

    def modifier_set(self, *, modifier: Modifier, object_id: int) -> ModifierChangedData:
        """Replace one complete typed modifier. Version 1. See docs/MODIFIER_CATEGORIES.md#modifier-command-set."""
        args: dict[str, Any] = {'modifier': modifier, 'object_id': object_id}
        return cast(ModifierChangedData, self._client.command('modifier.set', **args))

    def modifier_remove(self, *, modifier_id: int, object_id: int) -> ModifierChangedData:
        """Remove one modifier by stable ID. Version 1. See docs/MODIFIER_CATEGORIES.md#modifier-command-remove."""
        args: dict[str, Any] = {'modifier_id': modifier_id, 'object_id': object_id}
        return cast(ModifierChangedData, self._client.command('modifier.remove', **args))

    def modifier_move(self, *, index: int, modifier_id: int, object_id: int) -> ModifierChangedData:
        """Move a modifier to a stack index. Version 1. See docs/MODIFIER_CATEGORIES.md#modifier-command-move."""
        args: dict[str, Any] = {'index': index, 'modifier_id': modifier_id, 'object_id': object_id}
        return cast(ModifierChangedData, self._client.command('modifier.move', **args))

    def modifier_apply(self, *, modifier_id: int, object_id: int, target: EvaluationTarget) -> ModifierAppliedData:
        """Apply a modifier stack prefix. Version 1. See docs/MODIFIER_CATEGORIES.md#modifier-command-apply."""
        args: dict[str, Any] = {'modifier_id': modifier_id, 'object_id': object_id, 'target': target}
        return cast(ModifierAppliedData, self._client.command('modifier.apply', **args))

    def material_create(self, *, material: Material) -> MaterialCreatedData:
        """Create a shared scene-linear PBR material. Version 1. See docs/AGENT_API.md#shared-pbr-materials."""
        args: dict[str, Any] = {'material': material}
        return cast(MaterialCreatedData, self._client.command('material.create', **args))

    def material_set(self, *, material: Material, name: str) -> MaterialChangedData:
        """Replace complete PBR material values. Version 1. See docs/AGENT_API.md#shared-pbr-materials."""
        args: dict[str, Any] = {'material': material, 'name': name}
        return cast(MaterialChangedData, self._client.command('material.set', **args))

    def material_remove(self, *, name: str, unassign: bool | _Unset = _UNSET) -> MaterialChangedData:
        """Remove a material with explicit unassignment when needed. Version 1. See docs/AGENT_API.md#shared-pbr-materials."""
        args: dict[str, Any] = {'name': name}
        if unassign is not _UNSET:
            args['unassign'] = unassign
        return cast(MaterialChangedData, self._client.command('material.remove', **args))

    def material_unassign(self, *, object_id: int) -> ChangedData:
        """Return one object to viewport clay. Version 1. See docs/AGENT_API.md#shared-pbr-materials."""
        args: dict[str, Any] = {'object_id': object_id}
        return cast(ChangedData, self._client.command('material.unassign', **args))

    def material_assign(self, *, material: str, object_id: int) -> ChangedData:
        """Assign an existing material to an object. Version 1. See docs/AGENT_API.md#shared-pbr-materials."""
        args: dict[str, Any] = {'material': material, 'object_id': object_id}
        return cast(ChangedData, self._client.command('material.assign', **args))

    def material_add_slot(self, *, material: str, object_id: int) -> ChangedData:
        """Append an existing material to an object's ordered face-slot list. Version 1. See docs/AGENT_API.md#shared-pbr-materials."""
        args: dict[str, Any] = {'material': material, 'object_id': object_id}
        return cast(ChangedData, self._client.command('material.add_slot', **args))

    def material_remove_slot(self, *, object_id: int, slot: int) -> ChangedData:
        """Remove one object material slot and clear or remap its face users. Version 1. See docs/AGENT_API.md#shared-pbr-materials."""
        args: dict[str, Any] = {'object_id': object_id, 'slot': slot}
        return cast(ChangedData, self._client.command('material.remove_slot', **args))

    def material_assign_faces(self, *, face_ids: list[int], object_id: int, slot: int) -> ChangedData:
        """Assign one material slot to explicit source faces. Version 1. See docs/AGENT_API.md#shared-pbr-materials."""
        args: dict[str, Any] = {'face_ids': face_ids, 'object_id': object_id, 'slot': slot}
        return cast(ChangedData, self._client.command('material.assign_faces', **args))

    def material_clear_faces(self, *, face_ids: list[int], object_id: int) -> ChangedData:
        """Clear explicit face slots and restore object fallback material. Version 1. See docs/AGENT_API.md#shared-pbr-materials."""
        args: dict[str, Any] = {'face_ids': face_ids, 'object_id': object_id}
        return cast(ChangedData, self._client.command('material.clear_faces', **args))

    def render_settings(self, *, settings: RenderSettings) -> ChangedData:
        """Replace persisted camera, lights, and output settings. Version 1. See docs/RENDERING.md."""
        args: dict[str, Any] = {'settings': settings}
        return cast(ChangedData, self._client.command('render.settings', **args))

    def render_apply_light_preset(self, *, preset: LightPreset) -> ChangedData:
        """Replace environment and point lights with a deterministic lighting preset. Version 1. See docs/RENDERING.md."""
        args: dict[str, Any] = {'preset': preset}
        return cast(ChangedData, self._client.command('render.apply_light_preset', **args))

    def animation_set_frame(self, *, frame: float) -> ChangedData:
        """Set the current scene frame. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'frame': frame}
        return cast(ChangedData, self._client.command('animation.set_frame', **args))

    def animation_set_settings(self, *, settings: AnimationSettings) -> ChangedData:
        """Set playback range and frame rate. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'settings': settings}
        return cast(ChangedData, self._client.command('animation.set_settings', **args))

    def animation_insert_transform_keyframe(self, *, frame: float, object_id: int) -> AnimationChangedData:
        """Insert or replace a transform key. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'frame': frame, 'object_id': object_id}
        return cast(AnimationChangedData, self._client.command('animation.insert_transform_keyframe', **args))

    def animation_set_transform_keyframe(self, *, keyframe: TransformKeyframe, object_id: int) -> AnimationChangedData:
        """Set one complete transform keyframe. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'keyframe': keyframe, 'object_id': object_id}
        return cast(AnimationChangedData, self._client.command('animation.set_transform_keyframe', **args))

    def animation_remove_transform_keyframe(self, *, frame: float, object_id: int) -> AnimationChangedData:
        """Remove a transform keyframe. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'frame': frame, 'object_id': object_id}
        return cast(AnimationChangedData, self._client.command('animation.remove_transform_keyframe', **args))

    def animation_set_property_keyframe(self, *, keyframe: PropertyKeyframe, target: PropertyTarget) -> PropertyAnimationChangedData:
        """Set one typed modifier or shared-material property keyframe. Version 1. See docs/PROPERTY_ANIMATION.md."""
        args: dict[str, Any] = {'keyframe': keyframe, 'target': target}
        return cast(PropertyAnimationChangedData, self._client.command('animation.set_property_keyframe', **args))

    def animation_insert_property_keyframe(self, *, frame: float, target: PropertyTarget) -> PropertyAnimationChangedData:
        """Insert the sampled property value at a frame, preserving existing interpolation. Version 1. See docs/PROPERTY_ANIMATION.md."""
        args: dict[str, Any] = {'frame': frame, 'target': target}
        return cast(PropertyAnimationChangedData, self._client.command('animation.insert_property_keyframe', **args))

    def animation_remove_property_keyframe(self, *, frame: float, target: PropertyTarget) -> PropertyAnimationChangedData:
        """Remove one property keyframe and retire an empty track. Version 1. See docs/PROPERTY_ANIMATION.md."""
        args: dict[str, Any] = {'frame': frame, 'target': target}
        return cast(PropertyAnimationChangedData, self._client.command('animation.remove_property_keyframe', **args))

    def animation_clear_property_track(self, *, target: PropertyTarget) -> PropertyAnimationChangedData:
        """Remove a property track and restore its editable base value. Version 1. See docs/PROPERTY_ANIMATION.md."""
        args: dict[str, Any] = {'target': target}
        return cast(PropertyAnimationChangedData, self._client.command('animation.clear_property_track', **args))

    def animation_add_shape_key(self, *, name: str, object_id: int) -> AnimationChangedData:
        """Add a named object-local shape key. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'name': name, 'object_id': object_id}
        return cast(AnimationChangedData, self._client.command('animation.add_shape_key', **args))

    def animation_set_shape_key(self, *, object_id: int, shape_key: ShapeKey) -> AnimationChangedData:
        """Replace one complete shape key. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'object_id': object_id, 'shape_key': shape_key}
        return cast(AnimationChangedData, self._client.command('animation.set_shape_key', **args))

    def animation_remove_shape_key(self, *, object_id: int, shape_key_id: int) -> AnimationChangedData:
        """Remove a shape key. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'object_id': object_id, 'shape_key_id': shape_key_id}
        return cast(AnimationChangedData, self._client.command('animation.remove_shape_key', **args))

    def animation_set_shape_key_vertices(self, *, object_id: int, shape_key_id: int, vertices: list[ShapeKeyVertex]) -> AnimationChangedData:
        """Replace shape-key vertex targets. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'object_id': object_id, 'shape_key_id': shape_key_id, 'vertices': vertices}
        return cast(AnimationChangedData, self._client.command('animation.set_shape_key_vertices', **args))

    def animation_transform_shape_key(self, *, object_id: int, shape_key_id: int, targets: ComponentTargets, transform: Transform, pivot: Union['list[float]', 'None'] | _Unset = _UNSET, space: TransformSpace | _Unset = _UNSET) -> AnimationChangedData:
        """Move, rotate or scale one shape-key target without changing the basis. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'object_id': object_id, 'shape_key_id': shape_key_id, 'targets': targets, 'transform': transform}
        if pivot is not _UNSET:
            args['pivot'] = pivot
        if space is not _UNSET:
            args['space'] = space
        return cast(AnimationChangedData, self._client.command('animation.transform_shape_key', **args))

    def animation_set_shape_key_keyframe(self, *, frame: float, object_id: int, shape_key_id: int, weight: float, interpolation: Interpolation | _Unset = _UNSET) -> AnimationChangedData:
        """Set one animated shape-key weight. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'frame': frame, 'object_id': object_id, 'shape_key_id': shape_key_id, 'weight': weight}
        if interpolation is not _UNSET:
            args['interpolation'] = interpolation
        return cast(AnimationChangedData, self._client.command('animation.set_shape_key_keyframe', **args))

    def animation_remove_shape_key_keyframe(self, *, frame: float, object_id: int, shape_key_id: int) -> AnimationChangedData:
        """Remove a shape-key weight key. Version 1. See docs/AGENT_API.md#animation-and-deformation."""
        args: dict[str, Any] = {'frame': frame, 'object_id': object_id, 'shape_key_id': shape_key_id}
        return cast(AnimationChangedData, self._client.command('animation.remove_shape_key_keyframe', **args))

    def animation_add_action(self, *, action: AnimationAction) -> AnimationLibraryChangedData:
        """Add a named reusable transform and shape-key action. Version 1. See docs/ANIMATION_KEYFRAMES.md."""
        args: dict[str, Any] = {'action': action}
        return cast(AnimationLibraryChangedData, self._client.command('animation.add_action', **args))

    def animation_duplicate_action(self, *, name: str, source: str) -> AnimationLibraryChangedData:
        """Duplicate a named animation action under a new name. Version 1. See docs/ANIMATION_KEYFRAMES.md."""
        args: dict[str, Any] = {'name': name, 'source': source}
        return cast(AnimationLibraryChangedData, self._client.command('animation.duplicate_action', **args))

    def animation_assign_action(self, *, action: str, object_id: int) -> AnimationLibraryChangedData:
        """Assign a named action to an object, replacing its transform and shape-key tracks. Version 1. See docs/ANIMATION_KEYFRAMES.md."""
        args: dict[str, Any] = {'action': action, 'object_id': object_id}
        return cast(AnimationLibraryChangedData, self._client.command('animation.assign_action', **args))

    def animation_add_clip(self, *, clip: AnimationClip) -> AnimationLibraryChangedData:
        """Add a named timeline clip referencing an animation action. Version 1. See docs/ANIMATION_KEYFRAMES.md."""
        args: dict[str, Any] = {'clip': clip}
        return cast(AnimationLibraryChangedData, self._client.command('animation.add_clip', **args))
