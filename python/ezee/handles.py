"""Lightweight Python handles for stable EZEE scene IDs.

Handles deliberately subclass :class:`int`.  They therefore remain valid
arguments to the existing SDK helpers and remain JSON serializable, while
offering a small object-oriented facade for the most common modeling flow.
They never cache scene data: ``inspect()``, ``evaluate()``, and ``data()``
always read the current document through the owning client.
"""
from __future__ import annotations

from typing import Any, Literal, TYPE_CHECKING

from .commands import (
    MaterialProperty, ModifierProperty, PropertyTarget,
    PropertyTargetValue0, PropertyTargetValue1, PropertyValue,
    SimpleDeformAxis, SimpleDeformMode,
)

BevelBoundaryMode = Literal["closed_only", "open_interior_edges", "boundary_vertices"]

if TYPE_CHECKING:
    from . import Client


class _IdHandle(int):
    """An integer ID that retains its owning client for convenience calls."""

    _client: Any

    def __new__(cls, value: int, client: Any):
        value = int(value)
        if value < 1:
            raise ValueError("EZEE handles require a positive stable ID")
        handle = int.__new__(cls, value)
        handle._client = client
        handle._project_id = getattr(client, "project_id", None)
        return handle

    @property
    def id(self) -> int:
        """The plain stable ID used on the wire."""
        current_project = getattr(self._client, "project_id", None)
        if self._project_id is not None and current_project != self._project_id:
            # Import lazily to avoid the Client -> handles import cycle.
            from . import EzeeError
            raise EzeeError(
                "stale_handle",
                "This handle belongs to a different EZEE project; rediscover the object.",
            )
        return int(self)

    @property
    def client(self) -> Any:
        """The client that owns this handle."""
        return self._client


class ComponentHandle(_IdHandle):
    """A source vertex, edge, or face ID scoped to one object.

    Component handles are intentionally integer-compatible.  A topology edit
    can retire the represented ID, so methods rediscover the live object rather
    than pretending that a component handle is permanent.
    """

    def __new__(cls, object_handle: "ObjectHandle", component_id: int, kind: str):
        handle = super().__new__(cls, component_id, object_handle.client)
        handle.object = object_handle
        handle.kind = kind
        return handle

    object: "ObjectHandle"
    kind: str

    def select(self) -> "ComponentHandle":
        """Select this component as the active source component."""
        if self.kind == "vertex":
            self.object.client.select_vertices(self.object.id, [self.id])
        elif self.kind == "face":
            self.object.client.select_faces(self.object.id, [self.id])
        else:
            raise ValueError("edge component selection requires an endpoint pair")
        return self


class ModifierHandle(_IdHandle):
    """A stable modifier ID scoped to one object."""

    def __new__(cls, object_handle: "ObjectHandle", modifier_id: int):
        handle = super().__new__(cls, modifier_id, object_handle.client)
        handle.object = object_handle
        return handle

    object: "ObjectHandle"

    def data(self) -> dict[str, Any]:
        """Read the current typed modifier entry from the owning object."""
        for modifier in self.object.inspect().get("modifiers", []):
            data = modifier.get("data", {})
            if data.get("id") == self.id:
                return modifier
        raise KeyError(f"modifier {self.id} is not present on object {self.object.id}")

    def set(self, modifier: dict[str, Any]) -> "ModifierHandle":
        """Replace the complete typed modifier entry atomically."""
        self.object.client.modifier_set(self.object.id, modifier)
        return self

    def remove(self) -> dict[str, Any]:
        """Remove this modifier and return the command result."""
        return self.object.client.modifier_remove(self.object.id, self.id)

    def move(self, index: int) -> "ModifierHandle":
        """Move this modifier to a stack index."""
        self.object.client.modifier_move(self.object.id, self.id, index)
        return self

    def apply(self, target: str = "viewport") -> dict[str, Any]:
        """Apply the modifier stack prefix through this modifier."""
        return self.object.client.modifier_apply(self.object.id, self.id, target)

    def property_target(self, property: ModifierProperty) -> PropertyTarget:
        """Build a stable, explicitly scoped modifier-animation target."""
        return {"type": "modifier", "object_id": self.object.id,
                "modifier_id": self.id, "property": property}

    def set_keyframe(self, property: ModifierProperty, frame: float,
                      value: PropertyValue,
                      interpolation: str = "linear") -> dict[str, Any]:
        """Key a supported property without changing this modifier's base."""
        return self.object.client.set_property_keyframe(
            self.property_target(property), frame, value, interpolation)

    def insert_keyframe(self, property: ModifierProperty, frame: float) -> dict[str, Any]:
        return self.object.client.insert_property_keyframe(self.property_target(property), frame)

    def remove_keyframe(self, property: ModifierProperty, frame: float) -> dict[str, Any]:
        return self.object.client.remove_property_keyframe(self.property_target(property), frame)

    def clear_track(self, property: ModifierProperty) -> dict[str, Any]:
        return self.object.client.clear_property_track(self.property_target(property))


class ObjectHandle(_IdHandle):
    """A live, lightweight handle around one stable object ID.

    The handle contains no scene snapshot.  It is safe to pass anywhere an
    integer object ID was accepted before, and convenience methods route all
    edits through the same typed command/revision path as :class:`Client`.
    """

    def inspect(self) -> dict[str, Any]:
        """Read the current object snapshot."""
        return self.client.object(self.id)

    def data(self) -> dict[str, Any]:
        """Alias for :meth:`inspect`, useful in fluent scripts."""
        return self.inspect()

    def edges(self) -> list[dict[str, Any]]:
        return self.client.edges(self.id)

    def evaluate(self, target: str = "viewport", frame: float | None = None) -> dict[str, Any]:
        return self.client.evaluate(self.id, target=target, frame=frame)

    def diagnostics(self, target: str = "source", frame: float | None = None) -> dict[str, Any]:
        return self.client.mesh_diagnostics(self.id, target=target, frame=frame)

    def face(self, face_id: int) -> ComponentHandle:
        return ComponentHandle(self, face_id, "face")

    def vertex(self, vertex_id: int) -> ComponentHandle:
        return ComponentHandle(self, vertex_id, "vertex")

    def select(self) -> "ObjectHandle":
        self.client.command("scene.select_object", id=self.id)
        return self

    def rename(self, name: str) -> "ObjectHandle":
        self.client.command("scene.rename", object_id=self.id, name=name)
        return self

    def hide(self, hidden: bool = True) -> "ObjectHandle":
        self.client.command("scene.hide", object_id=self.id, hidden=hidden)
        return self

    def delete(self) -> dict[str, Any]:
        return self.client.command("scene.delete", object_id=self.id)

    def duplicate(self) -> "ObjectHandle":
        result = self.client.command("scene.duplicate", object_id=self.id)
        return ObjectHandle(result["id"], self.client)

    def detach_faces(self, face_ids: list[int], *, name: str = "Detached",
                     copy: bool = False) -> dict[str, Any]:
        """Move/copy source faces; return the new ID and topology metadata."""
        return self.client.detach_faces(self.id, face_ids, name=name, copy=copy)

    def attach_objects(self, object_ids: list[int | ObjectHandle], *,
                       bake_evaluated: bool = False,
                       evaluation_target: str = "viewport") -> dict[str, Any]:
        """Attach explicit objects into this target; return source-ID remaps."""
        return self.client.attach_objects(self.id, object_ids,
                                          bake_evaluated=bake_evaluated,
                                          evaluation_target=evaluation_target)

    def transform(self, transform: dict[str, Any]) -> "ObjectHandle":
        self.client.command("scene.transform", object_id=self.id, transform=transform)
        return self

    def freeze_transforms(self, *, bake_animation: bool = False) -> dict[str, Any]:
        """Move current object TRS into a final editable XForm modifier."""
        return self.client.freeze_transforms(self.id, bake_animation=bake_animation)

    def reset_transforms(self, *, clear_animation: bool = False) -> dict[str, Any]:
        """Return object TRS to identity, changing world placement."""
        return self.client.reset_transforms(self.id, clear_animation=clear_animation)

    def freeze_transform_channels(self, *, translation: bool = True,
                                  rotation: bool = True, scale: bool = True,
                                  bake_animation: bool = False) -> dict[str, Any]:
        """Freeze selected TRS groups while preserving this object's world pose."""
        return self.client.freeze_transform_channels(
            self.id, translation=translation, rotation=rotation, scale=scale,
            bake_animation=bake_animation)

    def reset_transform_channels(self, *, translation: bool = True,
                                 rotation: bool = True, scale: bool = True,
                                 clear_animation: bool = False) -> dict[str, Any]:
        """Reset selected TRS groups on this object."""
        return self.client.reset_transform_channels(
            self.id, translation=translation, rotation=rotation, scale=scale,
            clear_animation=clear_animation)

    def transform_components(self, targets: dict[str, Any], transform: dict[str, Any], *,
                             space: str = "local", pivot: list[float] | None = None) -> dict[str, Any]:
        return self.client.transform_components(
            self.id, targets, transform, space=space, pivot=pivot
        )

    def bridge_edge_loops(self, edges: list[dict[str, int]], *, spans: int = 1,
                          twist: int = 0, taper: float = 1.0) -> dict[str, Any]:
        return self.client.bridge_edge_loops(self.id, edges, spans=spans, twist=twist, taper=taper)

    def connect_edges(self, edges: list[dict[str, int]], *, segments: int = 1,
                      slide: float = 0.0) -> dict[str, Any]:
        return self.client.connect_edges(self.id, edges, segments=segments, slide=slide)

    def transform_shape_key(self, shape_key_id: int, targets: dict[str, Any],
                            transform: dict[str, Any], *, space: str = "local",
                            pivot: list[float] | None = None) -> dict[str, Any]:
        return self.client.transform_shape_key(
            self.id, shape_key_id, targets, transform, space=space, pivot=pivot
        )

    def select_vertices(self, vertex_ids: list[int]) -> "ObjectHandle":
        self.client.select_vertices(self.id, [int(value) for value in vertex_ids])
        return self

    def modify_component_selection(self, mode: str, operation: str, *,
                                   seeds: dict[str, Any] | None = None) -> dict[str, Any]:
        """Expand an explicit source selection through the shared command engine."""
        return self.client.modify_component_selection(self.id, mode, operation, seeds=seeds)

    def fill_holes(self, edges: list[dict[str, int]], *, triangulate: bool = False,
                   material_slot: int | None = None) -> dict[str, Any]:
        return self.client.fill_holes(self.id, edges, triangulate=triangulate,
                                      material_slot=material_slot)

    def triangulate_faces(self, face_ids: list[int]) -> dict[str, Any]:
        return self.client.triangulate_faces(self.id, face_ids)

    def quadrangulate_faces(self, face_ids: list[int]) -> dict[str, Any]:
        return self.client.quadrangulate_faces(self.id, face_ids)

    def knife(self, cuts: list[dict[str, Any]]) -> dict[str, Any]:
        return self.client.knife(self.id, cuts)

    def select_faces(self, face_ids: list[int]) -> "ObjectHandle":
        self.client.select_faces(self.id, [int(value) for value in face_ids])
        return self

    def select_edges(self, edges: list[dict[str, int]]) -> "ObjectHandle":
        self.client.select_edges(self.id, edges)
        return self

    def inset(self, face_ids: list[int] | None = None, amount: float = 0.1, *,
              percentage: bool = False, individual: bool = True) -> list[ComponentHandle]:
        ids = [int(value) for value in (face_ids or [])]
        selected = self.client.inset(self.id, ids, amount, percentage=percentage,
                                    individual=individual)
        return [self.face(value) for value in selected]

    def extrude(self, face_ids: list[int] | None = None, distance: float = 0.1, *,
                individual: bool = False, direction: list[float] | None = None) -> list[ComponentHandle]:
        ids = [int(value) for value in (face_ids or [])]
        selected = self.client.extrude(self.id, ids, distance, individual=individual,
                                      direction=direction)
        return [self.face(value) for value in selected]

    def loop_cut(self, edge: dict[str, int], position: float = 0.5) -> dict[str, Any]:
        return self.client.loop_cut(self.id, edge, position)

    def loop_cut_multiple(self, edge: dict[str, int], count: int = 2,
                          slide: float = 0.0) -> dict[str, Any]:
        return self.client.loop_cut_multiple(self.id, edge, count, slide)

    def loop_cut_offset(self, edge: dict[str, int], count: int = 2,
                        offset: float = 0.0) -> dict[str, Any]:
        return self.client.loop_cut_offset(self.id, edge, count, offset)

    def slide_edges(self, edges: list[dict[str, int]], factor: float) -> dict[str, Any]:
        return self.client.slide_edges(self.id, edges, factor)

    def bevel(self, width: float, *, segments: int = 1, profile: float = 0.5,
              miter: str = "auto", clamp_overlap: bool = False,
              profile_curve: list[list[float]] | None = None) -> dict[str, Any]:
        return self.client.bevel(self.id, width, segments=segments, profile=profile,
                                 miter=miter, clamp_overlap=clamp_overlap,
                                 profile_curve=profile_curve)

    def bevel_edges(self, edges: list[dict[str, int]], width: float, *,
                    segments: int = 1, profile: float = 0.5, miter: str = "auto",
                    clamp_overlap: bool = False,
                    profile_curve: list[list[float]] | None = None,
                    allow_open: bool = False) -> dict[str, Any]:
        return self.client.bevel_edges(self.id, edges, width, segments=segments,
                                       profile=profile, miter=miter,
                                       clamp_overlap=clamp_overlap,
                                       profile_curve=profile_curve, allow_open=allow_open)

    def bevel_vertices(self, vertex_ids: list[int], width: float, *,
                       segments: int = 1, profile: float = 0.5,
                       boundary: bool = False, clamp_overlap: bool = False,
                       profile_curve: list[list[float]] | None = None) -> dict[str, Any]:
        return self.client.bevel_vertices(
            self.id, [int(value) for value in vertex_ids], width,
            segments=segments, profile=profile, boundary=boundary,
            clamp_overlap=clamp_overlap, profile_curve=profile_curve
        )

    def merge_vertices(self, vertex_ids: list[int], distance: float) -> dict[str, Any]:
        return self.client.merge_vertices(
            self.id, [int(value) for value in vertex_ids], distance
        )

    def mirror(self, axis: str = "x", **kwargs: Any) -> dict[str, Any]:
        return self.client.mirror(self.id, axis=axis, **kwargs)

    def dissolve_edges(self, edges: list[dict[str, int]]) -> dict[str, Any]:
        return self.client.dissolve_edges(self.id, edges)

    def dissolve_vertices(self, vertex_ids: list[int]) -> dict[str, Any]:
        return self.client.dissolve_vertices(
            self.id, [int(value) for value in vertex_ids]
        )

    def add_bevel(self, width: float, *, name: str = "Bevel", segments: int = 1,
                  profile: float = 0.5, edge_mask: list[dict[str, int]] | None = None,
                  vertex_mask: list[int] | None = None, miter: str = "auto",
                  clamp_overlap: bool = False,
                  profile_curve: list[list[float]] | None = None,
                  boundary_mode: BevelBoundaryMode = "closed_only") -> ModifierHandle:
        modifier_id = self.client.add_bevel(
            self.id, width, name=name, segments=segments, profile=profile,
            edge_mask=edge_mask, vertex_mask=vertex_mask, miter=miter,
            clamp_overlap=clamp_overlap, profile_curve=profile_curve,
            boundary_mode=boundary_mode
        )
        return ModifierHandle(self, modifier_id)

    def add_mirror(self, axis: str = "x", **kwargs: Any) -> ModifierHandle:
        return ModifierHandle(self, self.client.add_mirror(self.id, axis=axis, **kwargs))

    def add_boolean(self, operand_object_id: int | ObjectHandle, *, name: str = "Boolean",
                    operation: str = "difference",
                    operand_material_slot: int | None = None) -> ModifierHandle:
        """Add a live Boolean referring to another object in this scene."""
        return self.client.add_boolean(self.id, operand_object_id, name=name,
                                       operation=operation, operand_material_slot=operand_material_slot)

    def add_simple_deform(self, *, mode: SimpleDeformMode = "bend", axis: SimpleDeformAxis = "z",
                          angle_degrees: float = 45.0, factor: float = 0.0,
                          length: float = 2.0, origin: list[float] | None = None,
                          limits: list[float] | None = None, falloff: float = 0.0,
                          name: str = "Simple Deform") -> ModifierHandle:
        return self.client.add_simple_deform(
            self.id, mode=mode, axis=axis, angle_degrees=angle_degrees,
            factor=factor, length=length, origin=origin,
            limits=limits, falloff=falloff, name=name)

    def add_array(self, count: int = 2, **kwargs: Any) -> ModifierHandle:
        return ModifierHandle(self, self.client.add_array(self.id, count=count, **kwargs))

    def add_solidify(self, thickness: float, **kwargs: Any) -> ModifierHandle:
        return ModifierHandle(self, self.client.add_solidify(self.id, thickness, **kwargs))

    def add_subdivision(self, levels: int = 1, **kwargs: Any) -> ModifierHandle:
        return ModifierHandle(self, self.client.add_subdivision(self.id, levels, **kwargs))

    def add_weighted_normal(self, strength: float = 1.0, **kwargs: Any) -> ModifierHandle:
        return ModifierHandle(self, self.client.add_weighted_normal(self.id, strength, **kwargs))

    def add_transform(self, transform: dict[str, Any], *, name: str = "XForm") -> ModifierHandle:
        return ModifierHandle(self, self.client.add_transform(self.id, transform, name=name))

    def modifier(self, modifier_id: int) -> ModifierHandle:
        return ModifierHandle(self, modifier_id)

    def set_modifier_keyframe(self, modifier_id: int, property: ModifierProperty, frame: float,
                               value: PropertyValue,
                               interpolation: str = "linear") -> dict[str, Any]:
        return self.modifier(modifier_id).set_keyframe(property, frame, value, interpolation)

    def set_material_keyframe(self, material: str, property: MaterialProperty, frame: float,
                               value: PropertyValue,
                               interpolation: str = "linear") -> dict[str, Any]:
        return self.client.set_material_keyframe(material, property, frame, value, interpolation)

    def insert_modifier_keyframe(self, modifier_id: int, property: ModifierProperty,
                                  frame: float) -> dict[str, Any]:
        return self.modifier(modifier_id).insert_keyframe(property, frame)

    def remove_modifier_keyframe(self, modifier_id: int, property: ModifierProperty,
                                  frame: float) -> dict[str, Any]:
        return self.modifier(modifier_id).remove_keyframe(property, frame)

    def clear_modifier_track(self, modifier_id: int, property: ModifierProperty) -> dict[str, Any]:
        return self.modifier(modifier_id).clear_track(property)

    def assign_material(self, name: str) -> "ObjectHandle":
        self.client.assign_material(self.id, name)
        return self

    def unassign_material(self) -> "ObjectHandle":
        self.client.unassign_material(self.id)
        return self

    def add_material_slot(self, material: str) -> "ObjectHandle":
        self.client.add_material_slot(self.id, material)
        return self

    def remove_material_slot(self, slot: int) -> "ObjectHandle":
        self.client.remove_material_slot(self.id, slot)
        return self

    def assign_face_material(self, face_ids: list[int], slot: int) -> "ObjectHandle":
        self.client.assign_face_material(self.id, [int(value) for value in face_ids], slot)
        return self

    def clear_face_material(self, face_ids: list[int]) -> "ObjectHandle":
        self.client.clear_face_material(self.id, [int(value) for value in face_ids])
        return self

    def uv_box_project(self, tiles_per_meter: float = 1.0) -> "ObjectHandle":
        self.client.uv_box_project(self.id, tiles_per_meter)
        return self

    def uv_transform(self, face_ids: list[int] | None = None, *,
                      translation: list[float] | None = None,
                      rotation_degrees: float = 0.0,
                      scale: list[float] | None = None,
                      pivot: list[float] | None = None) -> "ObjectHandle":
        """Transform mapped source UV0 corners and return this live handle."""
        self.client.uv_transform(self.id, face_ids, translation=translation,
                                 rotation_degrees=rotation_degrees, scale=scale, pivot=pivot)
        return self

    def uv_pack_islands(self, face_ids: list[int] | None = None, *,
                        padding: float = 0.04) -> "ObjectHandle":
        """Pack complete mapped UV0 islands and return this live handle."""
        self.client.uv_pack_islands(self.id, face_ids, padding=padding)
        return self

    def uv_unwrap_conformal(self, face_ids: list[int] | None = None) -> "ObjectHandle":
        """Conformally flatten complete mapped disk charts and return this handle."""
        self.client.uv_unwrap_conformal(self.id, face_ids)
        return self

    def add_shape_key(self, name: str) -> int:
        return self.client.add_shape_key(self.id, name)

    def insert_transform_keyframe(self, frame: float) -> "ObjectHandle":
        self.client.insert_transform_keyframe(self.id, frame)
        return self


def to_wire(value: Any) -> Any:
    """Recursively turn handles into guarded plain IDs before JSON encoding."""
    if isinstance(value, _IdHandle):
        # Client helpers historically accepted plain IDs from another session
        # after a save/reopen.  Keep that wire-level compatibility; methods
        # invoked on the handle itself still use ``id`` and enforce its
        # project/session guard.
        return int(value)
    if isinstance(value, dict):
        return {key: to_wire(item) for key, item in value.items()}
    if isinstance(value, list):
        return [to_wire(item) for item in value]
    if isinstance(value, tuple):
        return [to_wire(item) for item in value]
    return value


__all__ = ["ComponentHandle", "ModifierHandle", "ObjectHandle", "to_wire"]
