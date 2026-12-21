"""Asynchronous Python client for the local EZEE service.

This module deliberately wraps the synchronous :class:`ezee.Client` instead of
duplicating protocol or command logic.  Requests run in worker threads so an
async agent can keep its event loop responsive while the native Rust service
continues to own ordering, revision guards, and validation.

The client never reconnects implicitly after a timeout or transport failure.
Call :meth:`AsyncClient.reconnect` or :meth:`AsyncClient.replace_session`
explicitly when the caller has decided whether a new headless document or the
same saved project should be opened.
"""
from __future__ import annotations

import asyncio
from dataclasses import dataclass
from pathlib import Path
from typing import Any, AsyncIterator, Callable, Coroutine, TypeVar

from . import Client, EzeeError
from .commands import (
    LightPreset, MaterialProperty, ModifierProperty, PropertyTarget,
    PropertyTargetValue0, PropertyTargetValue1, PropertyValue,
    SimpleDeformAxis, SimpleDeformMode,
)


T = TypeVar("T")


@dataclass(frozen=True)
class ReconnectPolicy:
    """Bounded retry settings for an explicit reconnect operation.

    A policy is only used by :meth:`AsyncClient.reconnect`; normal requests do
    not retry because a timed-out write may already have committed.
    """

    attempts: int = 3
    delay: float = 0.25
    max_delay: float = 2.0
    backoff: float = 2.0

    def __post_init__(self) -> None:
        if self.attempts < 1:
            raise ValueError("reconnect attempts must be at least one")
        if self.delay < 0 or self.max_delay < 0:
            raise ValueError("reconnect delays cannot be negative")
        if self.max_delay < self.delay:
            raise ValueError("reconnect max_delay must be at least delay")
        if self.backoff < 1:
            raise ValueError("reconnect backoff must be at least one")


class AsyncCommands:
    """Async facade over generated typed command methods."""

    def __init__(self, client: "AsyncClient") -> None:
        self._client = client

    def __getattr__(self, name: str) -> Callable[..., Coroutine[Any, Any, Any]]:
        async def invoke(*args: Any, **kwargs: Any) -> Any:
            return await self._client._call_sync(
                lambda sync: getattr(sync.commands, name)(*args, **kwargs)
            )

        invoke.__name__ = name
        invoke.__doc__ = f"Async wrapper for generated command method {name}."
        return invoke


class AsyncActions:
    """Async facade over generated native editor action methods."""

    def __init__(self, client: "AsyncClient") -> None:
        self._client = client

    def __getattr__(self, name: str) -> Callable[..., Coroutine[Any, Any, Any]]:
        async def invoke(*args: Any, **kwargs: Any) -> Any:
            return await self._client._call_sync(
                lambda sync: getattr(sync.actions, name)(*args, **kwargs)
            )

        invoke.__name__ = name
        invoke.__doc__ = f"Async wrapper for generated native action method {name}."
        return invoke


class AsyncRenderJob:
    """Stable handle for one asynchronous still or frame-range render."""

    def __init__(self, client: "AsyncClient", status: dict[str, Any]) -> None:
        job_id = status.get("job_id")
        if not isinstance(job_id, str) or not job_id:
            raise ValueError("render start response did not include a job_id")
        self._client = client
        self.job_id = job_id
        self.started = status

    async def status(self) -> dict[str, Any]:
        """Return the latest retained status for this job."""
        return await self._client.render_job(self.job_id)

    async def cancel(self) -> dict[str, Any]:
        """Request cancellation and return the service's status response."""
        return await self._client.cancel_render(self.job_id)

    async def wait(self, *, poll_interval: float = 0.05,
                   timeout: float | None = None) -> dict[str, Any]:
        """Wait without blocking the event loop until the job is terminal."""
        return await self._client.wait_render(
            self.job_id, poll_interval=poll_interval, timeout=timeout
        )

    async def events(self, *, poll_interval: float = 0.05,
                     stop_on_terminal: bool = True) -> AsyncIterator[dict[str, Any]]:
        """Yield queued push events while this job is active.

        Push delivery must first be enabled with ``await app.render_subscribe()``.
        The generator also polls status so it terminates when the service has
        retained a terminal result but no final notification is available.
        """
        terminal = {"completed", "failed", "cancelled"}
        while True:
            for event in await self._client.poll_events():
                payload = event.get("params", event)
                if payload.get("job_id") == self.job_id:
                    yield event
            current = await self.status()
            if stop_on_terminal and current.get("state") in terminal:
                return
            await asyncio.sleep(max(0.0, poll_interval))


class AsyncObjectHandle(int):
    """Integer-compatible object handle for :class:`AsyncClient` scripts.

    Scene reads and edits remain awaitable; the handle stores only the stable
    object ID and its owning async client.
    """

    def __new__(cls, object_id: int, client: "AsyncClient"):
        object_id = int(object_id)
        if object_id < 1:
            raise ValueError("EZEE handles require a positive stable ID")
        handle = int.__new__(cls, object_id)
        handle._client = client
        return handle

    @property
    def id(self) -> int:
        return int(self)

    @property
    def client(self) -> "AsyncClient":
        return self._client

    async def inspect(self) -> dict[str, Any]:
        return await self.client.object(self.id)

    async def evaluate(self, target: str = "viewport", frame: float | None = None) -> dict[str, Any]:
        return await self.client.evaluate(self.id, target=target, frame=frame)

    async def edges(self) -> list[dict[str, Any]]:
        return await self.client.edges(self.id)

    async def select(self) -> "AsyncObjectHandle":
        await self.client.command("scene.select_object", id=self.id)
        return self

    async def rename(self, name: str) -> "AsyncObjectHandle":
        await self.client.command("scene.rename", object_id=self.id, name=name)
        return self

    async def hide(self, hidden: bool = True) -> "AsyncObjectHandle":
        await self.client.command("scene.hide", object_id=self.id, hidden=hidden)
        return self

    async def duplicate(self) -> "AsyncObjectHandle":
        result = await self.client.command("scene.duplicate", object_id=self.id)
        return AsyncObjectHandle(result["id"], self.client)

    async def detach_faces(self, face_ids: list[int], *, name: str = "Detached",
                           copy: bool = False) -> dict[str, Any]:
        return await self.client.detach_faces(self.id, face_ids, name=name, copy=copy)

    async def attach_objects(self, object_ids: list[int | AsyncObjectHandle], *,
                             bake_evaluated: bool = False,
                             evaluation_target: str = "viewport") -> dict[str, Any]:
        return await self.client.attach_objects(self.id, object_ids,
                                                bake_evaluated=bake_evaluated,
                                                evaluation_target=evaluation_target)

    async def freeze_transforms(self, *, bake_animation: bool = False) -> dict[str, Any]:
        """Await a pose-preserving object freeze through a final XForm."""
        return await self.client.freeze_transforms(self.id, bake_animation=bake_animation)

    async def reset_transforms(self, *, clear_animation: bool = False) -> dict[str, Any]:
        """Await an object TRS reset, changing world placement."""
        return await self.client.reset_transforms(self.id, clear_animation=clear_animation)

    async def freeze_transform_channels(self, *, translation: bool = True,
                                        rotation: bool = True, scale: bool = True,
                                        bake_animation: bool = False) -> dict[str, Any]:
        """Await pose-preserving Freeze of selected TRS groups."""
        return await self.client.freeze_transform_channels(
            self.id, translation=translation, rotation=rotation, scale=scale,
            bake_animation=bake_animation)

    async def reset_transform_channels(self, *, translation: bool = True,
                                       rotation: bool = True, scale: bool = True,
                                       clear_animation: bool = False) -> dict[str, Any]:
        """Await Reset of selected TRS groups."""
        return await self.client.reset_transform_channels(
            self.id, translation=translation, rotation=rotation, scale=scale,
            clear_animation=clear_animation)

    async def connect_edges(self, edges: list[dict[str, int]], *, segments: int = 1,
                            slide: float = 0.0) -> dict[str, Any]:
        return await self.client.connect_edges(self.id, edges, segments=segments, slide=slide)

    async def quadrangulate_faces(self, face_ids: list[int]) -> dict[str, Any]:
        return await self.client.quadrangulate_faces(self.id, face_ids)

    async def knife(self, cuts: list[dict[str, Any]]) -> dict[str, Any]:
        return await self.client.knife(self.id, cuts)

    async def delete(self) -> dict[str, Any]:
        return await self.client.command("scene.delete", object_id=self.id)

    async def inset(self, face_ids: list[int], amount: float, *, percentage: bool = False,
                    individual: bool = True) -> list[int]:
        return await self.client.inset(self.id, face_ids, amount, percentage=percentage,
                                       individual=individual)

    async def extrude(self, face_ids: list[int], distance: float, *, individual: bool = False,
                      direction: list[float] | None = None) -> list[int]:
        return await self.client.extrude(self.id, face_ids, distance, individual=individual,
                                         direction=direction)

    async def loop_cut(self, edge: dict[str, int], position: float = 0.5) -> dict[str, Any]:
        return await self.client.loop_cut(self.id, edge, position)

    async def loop_cut_multiple(self, edge: dict[str, int], count: int = 2,
                                slide: float = 0.0) -> dict[str, Any]:
        return await self.client.loop_cut_multiple(self.id, edge, count, slide)

    async def loop_cut_offset(self, edge: dict[str, int], count: int = 2,
                              offset: float = 0.0) -> dict[str, Any]:
        return await self.client.loop_cut_offset(self.id, edge, count, offset)

    async def slide_edges(self, edges: list[dict[str, int]],
                          factor: float) -> dict[str, Any]:
        return await self.client.slide_edges(self.id, edges, factor)

    async def merge_vertices(self, vertex_ids: list[int], distance: float) -> dict[str, Any]:
        return await self.client.merge_vertices(self.id, vertex_ids, distance)

    async def dissolve_edges(self, edges: list[dict[str, int]]) -> dict[str, Any]:
        return await self.client.dissolve_edges(self.id, edges)

    async def dissolve_vertices(self, vertex_ids: list[int]) -> dict[str, Any]:
        return await self.client.dissolve_vertices(self.id, vertex_ids)

    async def bevel(self, width: float, *, segments: int = 1,
                    profile: float = 0.5, miter: str = "auto",
                    clamp_overlap: bool = False,
                    profile_curve: list[list[float]] | None = None) -> dict[str, Any]:
        return await self.client.bevel(self.id, width, segments=segments, profile=profile,
                                      miter=miter, clamp_overlap=clamp_overlap,
                                      profile_curve=profile_curve)

    async def bevel_edges(self, edges: list[dict[str, int]], width: float, *,
                          segments: int = 1, profile: float = 0.5,
                          miter: str = "auto", clamp_overlap: bool = False,
                          profile_curve: list[list[float]] | None = None,
                          allow_open: bool = False) -> dict[str, Any]:
        return await self.client.bevel_edges(self.id, edges, width, segments=segments,
                                            profile=profile, miter=miter,
                                            clamp_overlap=clamp_overlap,
                                            profile_curve=profile_curve, allow_open=allow_open)

    async def bevel_vertices(self, vertex_ids: list[int], width: float, *,
                             segments: int = 1, profile: float = 0.5,
                             boundary: bool = False, clamp_overlap: bool = False,
                             profile_curve: list[list[float]] | None = None) -> dict[str, Any]:
        return await self.client.bevel_vertices(self.id, vertex_ids, width,
                                               segments=segments, profile=profile,
                                               boundary=boundary, clamp_overlap=clamp_overlap,
                                               profile_curve=profile_curve)

    async def add_bevel(self, width: float, **kwargs: Any) -> int:
        return await self.client.add_bevel(self.id, width, **kwargs)

    async def add_transform(self, transform: dict[str, Any], *, name: str = "XForm") -> int:
        """Append an XForm and return its stable modifier ID."""
        return await self.client.add_transform(self.id, transform, name=name)

    async def uv_transform(self, face_ids: list[int] | None = None, *,
                            translation: list[float] | None = None,
                            rotation_degrees: float = 0.0,
                            scale: list[float] | None = None,
                            pivot: list[float] | None = None) -> "AsyncObjectHandle":
        await self.client.uv_transform(self.id, face_ids, translation=translation,
                                       rotation_degrees=rotation_degrees, scale=scale, pivot=pivot)
        return self

    async def uv_pack_islands(self, face_ids: list[int] | None = None, *,
                              padding: float = 0.04) -> "AsyncObjectHandle":
        """Pack complete mapped UV0 islands and return this live handle."""
        await self.client.uv_pack_islands(self.id, face_ids, padding=padding)
        return self

    async def uv_unwrap_conformal(self, face_ids: list[int] | None = None) -> "AsyncObjectHandle":
        """Conformally flatten complete mapped disk charts and return this handle."""
        await self.client.uv_unwrap_conformal(self.id, face_ids)
        return self

    async def add_boolean(self, operand_object_id: int | AsyncObjectHandle, *, name: str = "Boolean",
                          operation: str = "difference",
                          operand_material_slot: int | None = None) -> int:
        """Add a live Boolean and return its stable modifier ID."""
        return await self.client.add_boolean(self.id, operand_object_id, name=name,
            operation=operation, operand_material_slot=operand_material_slot)

    async def add_simple_deform(self, *, mode: SimpleDeformMode = "bend", axis: SimpleDeformAxis = "z",
                                angle_degrees: float = 45.0, factor: float = 0.0,
                                length: float = 2.0, origin: list[float] | None = None,
                                limits: list[float] | None = None, falloff: float = 0.0,
                                name: str = "Simple Deform") -> int:
        return int(await self.client.add_simple_deform(
            self.id, mode=mode, axis=axis, angle_degrees=angle_degrees,
            factor=factor, length=length, origin=origin,
            limits=limits, falloff=falloff, name=name))

    def modifier_property_target(self, modifier_id: int, property: ModifierProperty) -> PropertyTarget:
        return {"type": "modifier", "object_id": self.id,
                "modifier_id": modifier_id, "property": property}

    async def set_modifier_keyframe(self, modifier_id: int, property: ModifierProperty, frame: float,
                                     value: PropertyValue,
                                     interpolation: str = "linear") -> dict[str, Any]:
        return await self.client.set_property_keyframe(
            self.modifier_property_target(modifier_id, property), frame, value, interpolation)

    async def insert_modifier_keyframe(self, modifier_id: int, property: ModifierProperty,
                                        frame: float) -> dict[str, Any]:
        return await self.client.insert_property_keyframe(
            self.modifier_property_target(modifier_id, property), frame)

    async def remove_modifier_keyframe(self, modifier_id: int, property: ModifierProperty,
                                        frame: float) -> dict[str, Any]:
        return await self.client.remove_property_keyframe(
            self.modifier_property_target(modifier_id, property), frame)

    async def clear_modifier_track(self, modifier_id: int, property: ModifierProperty) -> dict[str, Any]:
        return await self.client.clear_property_track(
            self.modifier_property_target(modifier_id, property))

    async def set_material_keyframe(self, material: str, property: MaterialProperty, frame: float,
                                     value: PropertyValue,
                                     interpolation: str = "linear") -> dict[str, Any]:
        return await self.client.set_material_keyframe(material, property, frame, value, interpolation)


class AsyncClient:
    """Responsive async facade over one owned or explicitly attached session.

    Construct the object and use ``async with`` (or call ``connect``) before
    issuing requests::

        async with AsyncClient(binary="ezee.exe") as app:
            cube = await app.create_cube("Async prop")
            job = await app.render_start("preview.png", overwrite=True)
            await job.wait()

    ``bridge=`` attaches to an existing native editor.  ``binary=`` creates a
    separate headless document.  Reconnects are explicit and can optionally
    open a saved project to avoid accidentally creating a replacement scene.
    """

    def __init__(self, binary: str | Path | None = None,
                 project: str | Path | None = None, timeout: float = 30.0,
                 bridge: str | Path | None = None,
                 reconnect_policy: ReconnectPolicy | None = None) -> None:
        self._binary = str(binary) if binary is not None else None
        self._project = str(project) if project is not None else None
        self._bridge = str(bridge) if bridge is not None else None
        self._timeout = timeout
        self._reconnect_policy = reconnect_policy or ReconnectPolicy()
        self._sync: Client | None = None
        self._connect_lock: asyncio.Lock | None = None
        self._session_generation = 0
        self._closed = False
        self._disconnected = False

        if self._bridge is not None and (self._binary is not None or self._project is not None):
            raise ValueError("bridge= cannot be combined with binary= or project=")

    @property
    def connected(self) -> bool:
        """Whether this facade currently owns a live sync client."""
        return self._sync is not None and not self._sync._closed

    @property
    def session_generation(self) -> int:
        """Monotonic number incremented whenever a session is replaced."""
        return self._session_generation

    @property
    def project_id(self) -> str | None:
        return self._sync.project_id if self._sync is not None else None

    @property
    def revision(self) -> int:
        return self._sync.revision if self._sync is not None else 0

    @property
    def attached(self) -> bool:
        return self._bridge is not None

    @property
    def commands(self) -> AsyncCommands:
        return AsyncCommands(self)

    @property
    def actions(self) -> AsyncActions:
        return AsyncActions(self)

    async def connect(self) -> "AsyncClient":
        """Create the configured session if it is not already connected."""
        if self._closed or self._disconnected:
            raise EzeeError(
                "service_closed",
                "EZEE async client is closed; call reconnect() or replace_session().",
            )
        if self._sync is not None and not self._sync._closed:
            return self
        if self._connect_lock is None:
            self._connect_lock = asyncio.Lock()
        async with self._connect_lock:
            if self._sync is None or self._sync._closed:
                self._sync = await asyncio.to_thread(
                    Client,
                    binary=self._binary,
                    project=self._project,
                    timeout=self._timeout,
                    bridge=self._bridge,
                )
                self._session_generation += 1
        return self

    async def close(self) -> None:
        """Close the current session without attempting a replacement."""
        self._closed = True
        sync = self._sync
        self._sync = None
        if sync is not None:
            await asyncio.to_thread(sync.close)

    async def replace_session(self, *, binary: str | Path | None = None,
                              project: str | Path | None = None,
                              bridge: str | Path | None = None,
                              timeout: float | None = None) -> "AsyncClient":
        """Explicitly replace the session configuration and connect.

        Passing ``project=`` is the safe way to recover a disconnected headless
        client with its last saved document.  A replacement session has its own
        revision/history state; callers should rediscover IDs and revision.
        """
        if bridge is not None and (binary is not None or project is not None):
            raise ValueError("bridge= cannot be combined with binary= or project=")
        await self.close()
        self._closed = False
        self._disconnected = False
        self._binary = str(binary) if binary is not None else None
        self._project = str(project) if project is not None else None
        self._bridge = str(bridge) if bridge is not None else None
        if timeout is not None:
            self._timeout = timeout
        return await self.connect()

    async def reconnect(self, *, policy: ReconnectPolicy | None = None,
                        project: str | Path | None = None) -> "AsyncClient":
        """Retry an explicit session replacement using bounded backoff.

        If ``project`` is omitted, the original headless project argument is
        reused.  A bridge reconnect re-reads its descriptor and authenticates a
        fresh connection.  No request is retried automatically.
        """
        selected = policy or self._reconnect_policy
        if project is not None:
            self._project = str(project)
        last_error: Exception | None = None
        delay = selected.delay
        for attempt in range(selected.attempts):
            try:
                await self.close()
                self._closed = False
                self._disconnected = False
                await self.connect()
                return self
            except Exception as error:  # preserve the original transport error
                last_error = error
                if attempt + 1 < selected.attempts:
                    await asyncio.sleep(min(delay, selected.max_delay))
                    delay = min(max(delay * selected.backoff, selected.delay), selected.max_delay)
        assert last_error is not None
        raise last_error

    async def _call_sync(self, callback: Callable[[Client], T]) -> T:
        await self.connect()
        sync = self._sync
        if sync is None:  # defensive: connect() either returns a client or raises
            raise EzeeError("service_closed", "EZEE async client is disconnected.")
        try:
            return await asyncio.to_thread(callback, sync)
        except (EzeeError, TimeoutError, OSError):
            # The synchronous layer closes itself on transport timeout. Keep the
            # async facade disconnected; reconnect remains an explicit action.
            if sync._closed:
                self._sync = None
                self._disconnected = True
            raise

    async def request(self, method: str,
                      params: dict[str, Any] | None = None) -> dict[str, Any]:
        """Issue one JSON-RPC request through the shared synchronous client."""
        return await self._call_sync(lambda sync: sync.request(method, params))

    async def inspect(self) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.inspect())

    async def import_obj(self, path: str | Path, *, meters_per_unit: float = 1.0,
                         up_axis: str = "z") -> dict[str, Any]:
        """Import OBJ with explicit source units/up-axis and a conversion report."""
        return await self._call_sync(lambda sync: sync.import_obj(
            path, meters_per_unit=meters_per_unit, up_axis=up_axis))

    async def boolean_preview(self, left_object_id: int | AsyncObjectHandle,
                              right_object_id: int | AsyncObjectHandle, *,
                              operation: str = "union", target: str = "source",
                              frame: float | None = None) -> dict[str, Any]:
        """Await the read-only generalized Boolean agent preflight.

        This mirrors :meth:`ezee.Client.boolean_preview`: it validates source or
        evaluated meshes and returns a revision/digest stability guard. It does
        not construct or publish geometry, allocate IDs, add a modifier, or
        mutate history.
        """
        return await self._call_sync(lambda sync: sync.boolean_preview(
            left_object_id, right_object_id, operation=operation,
            target=target, frame=frame))

    async def boolean_preview_contract(self) -> dict[str, Any]:
        """Return generalized Boolean preview metadata without reading a scene."""
        return await self._call_sync(lambda sync: sync.boolean_preview_contract())

    async def boolean_apply_preflight(
        self,
        left_object_id: int | AsyncObjectHandle,
        right_object_id: int | AsyncObjectHandle,
        *,
        operation: str = "union",
        target: str = "source",
        frame: float | None = None,
        expected_revision: int | None = None,
        expected_digest: str | None = None,
        dry_run: bool = True,
    ) -> dict[str, Any]:
        """Await the read-only, dry-run-only Boolean Apply gate report."""
        return await self._call_sync(lambda sync: sync.boolean_apply_preflight(
            left_object_id,
            right_object_id,
            operation=operation,
            target=target,
            frame=frame,
            expected_revision=expected_revision,
            expected_digest=expected_digest,
            dry_run=dry_run,
        ))

    async def summary(self, *, object_ids: list[int] | None = None,
                      selected_only: bool = False, include_hidden: bool = False,
                      target: str = "viewport", frame: float | None = None,
                      max_objects: int = 64) -> dict[str, Any]:
        """Await a bounded scene summary without blocking the event loop."""
        return await self._call_sync(lambda sync: sync.summary(
            object_ids=object_ids, selected_only=selected_only,
            include_hidden=include_hidden, target=target, frame=frame,
            max_objects=max_objects))

    async def snapshot(self, *, object_ids: list[int] | None = None,
                       selected_only: bool = False, include_hidden: bool = False,
                       target: str = "viewport", frame: float | None = None,
                       max_objects: int = 64, max_vertices: int = 4096,
                       max_edges: int = 8192) -> dict[str, Any]:
        """Await a bounded world-space wireframe snapshot of committed geometry."""
        return await self._call_sync(lambda sync: sync.snapshot(
            object_ids=object_ids, selected_only=selected_only,
            include_hidden=include_hidden, target=target, frame=frame,
            max_objects=max_objects, max_vertices=max_vertices, max_edges=max_edges))

    def object_handle(self, object_id: int) -> AsyncObjectHandle:
        """Return an integer-compatible async handle without a scene read."""
        return AsyncObjectHandle(object_id, self)

    handle = object_handle

    async def create_cube(self, name: str = "Cube", size: float = 2.0) -> AsyncObjectHandle:
        object_id = await self._call_sync(
            lambda sync: int(sync.create_cube(name=name, size=size))
        )
        return self.object_handle(object_id)

    async def detach_faces(self, object_id: int | AsyncObjectHandle,
                           face_ids: list[int], *, name: str = "Detached",
                           copy: bool = False) -> dict[str, Any]:
        """Await source-face detach/copy and its complete topology metadata."""
        return await self._call_sync(lambda sync: sync.detach_faces(
            object_id, face_ids, name=name, copy=copy))

    async def attach_objects(self, target_object_id: int | AsyncObjectHandle,
                             object_ids: list[int | AsyncObjectHandle], *,
                             bake_evaluated: bool = False,
                             evaluation_target: str = "viewport") -> dict[str, Any]:
        """Await an atomic source or evaluated-snapshot object attach."""
        return await self._call_sync(lambda sync: sync.attach_objects(
            target_object_id, object_ids, bake_evaluated=bake_evaluated,
            evaluation_target=evaluation_target))

    async def freeze_transforms(self, object_id: int | AsyncObjectHandle, *,
                                bake_animation: bool = False) -> dict[str, Any]:
        """Await pose-preserving Freeze; transform-animation baking is explicit."""
        return await self._call_sync(lambda sync: sync.freeze_transforms(
            object_id, bake_animation=bake_animation))

    async def reset_transforms(self, object_id: int | AsyncObjectHandle, *,
                               clear_animation: bool = False) -> dict[str, Any]:
        """Await identity TRS reset with explicit transform-key removal."""
        return await self._call_sync(lambda sync: sync.reset_transforms(
            object_id, clear_animation=clear_animation))

    async def freeze_transform_channels(self, object_id: int | AsyncObjectHandle, *,
                                        translation: bool = True, rotation: bool = True,
                                        scale: bool = True,
                                        bake_animation: bool = False) -> dict[str, Any]:
        """Await selected-channel Freeze, retaining the current world pose."""
        return await self._call_sync(lambda sync: sync.freeze_transform_channels(
            object_id, translation=translation, rotation=rotation, scale=scale,
            bake_animation=bake_animation))

    async def reset_transform_channels(self, object_id: int | AsyncObjectHandle, *,
                                       translation: bool = True, rotation: bool = True,
                                       scale: bool = True,
                                       clear_animation: bool = False) -> dict[str, Any]:
        """Await selected-channel Reset with explicit transform-key removal."""
        return await self._call_sync(lambda sync: sync.reset_transform_channels(
            object_id, translation=translation, rotation=rotation, scale=scale,
            clear_animation=clear_animation))

    async def add_transform(self, object_id: int | AsyncObjectHandle,
                            transform: dict[str, Any], *, name: str = "XForm") -> int:
        """Append an XForm and return its stable modifier ID."""
        return await self._call_sync(lambda sync: int(sync.add_transform(
            object_id, transform, name=name)))

    async def add_boolean(self, object_id: int | AsyncObjectHandle,
                          operand_object_id: int | AsyncObjectHandle, *, name: str = "Boolean",
                          operation: str = "difference",
                          operand_material_slot: int | None = None) -> int:
        """Await live scene CSG; return the same stable ID as other async modifiers."""
        return await self._call_sync(lambda sync: int(sync.add_boolean(
            object_id, operand_object_id, name=name, operation=operation,
            operand_material_slot=operand_material_slot)))

    async def add_simple_deform(self, object_id: int | AsyncObjectHandle, *,
                                mode: SimpleDeformMode = "bend", axis: SimpleDeformAxis = "z",
                                angle_degrees: float = 45.0, factor: float = 0.0,
                                length: float = 2.0, origin: list[float] | None = None,
                                limits: list[float] | None = None, falloff: float = 0.0,
                                name: str = "Simple Deform") -> int:
        return await self._call_sync(lambda sync: int(sync.add_simple_deform(
            object_id, mode=mode, axis=axis, angle_degrees=angle_degrees,
            factor=factor, length=length, origin=origin,
            limits=limits, falloff=falloff, name=name)))

    async def connect_edges(self, object_id: int | AsyncObjectHandle,
                            edges: list[dict[str, int]], *, segments: int = 1,
                            slide: float = 0.0) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.connect_edges(
            object_id, edges, segments=segments, slide=slide))

    async def quadrangulate_faces(self, object_id: int | AsyncObjectHandle,
                                 face_ids: list[int]) -> dict[str, Any]:
        """Await deterministic, seam-preserving selected-triangle pairing."""
        return await self._call_sync(lambda sync: sync.quadrangulate_faces(object_id, face_ids))

    async def knife(self, object_id: int | AsyncObjectHandle,
                    cuts: list[dict[str, Any]]) -> dict[str, Any]:
        """Await an atomic explicit source-face cut transaction."""
        return await self._call_sync(lambda sync: sync.knife(object_id, cuts))

    async def uv_pack_islands(self, object_id: int | AsyncObjectHandle,
                              face_ids: list[int] | None = None, *,
                              padding: float = 0.04) -> dict[str, Any]:
        """Pack complete UV0 islands through the shared synchronous command."""
        return await self._call_sync(lambda sync: sync.uv_pack_islands(
            object_id, face_ids, padding=padding))

    async def uv_unwrap_conformal(self, object_id: int | AsyncObjectHandle,
                                  face_ids: list[int] | None = None) -> dict[str, Any]:
        """Await deterministic LSCM unwrapping of complete mapped disk charts."""
        return await self._call_sync(lambda sync: sync.uv_unwrap_conformal(object_id, face_ids))

    async def uv_transform(self, object_id: int | AsyncObjectHandle,
                            face_ids: list[int] | None = None, *,
                            translation: list[float] | None = None,
                            rotation_degrees: float = 0.0,
                            scale: list[float] | None = None,
                            pivot: list[float] | None = None) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.uv_transform(
            object_id, face_ids, translation=translation,
            rotation_degrees=rotation_degrees, scale=scale, pivot=pivot))

    async def set_property_keyframe(self, target: PropertyTarget, frame: float,
                                     value: PropertyValue,
                                     interpolation: str = "linear") -> dict[str, Any]:
        """Await a modifier/material key through the shared command path."""
        return await self._call_sync(lambda sync: sync.set_property_keyframe(
            target, frame, value, interpolation))

    async def insert_property_keyframe(self, target: PropertyTarget,
                                        frame: float) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.insert_property_keyframe(target, frame))

    async def remove_property_keyframe(self, target: PropertyTarget,
                                        frame: float) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.remove_property_keyframe(target, frame))

    async def clear_property_track(self, target: PropertyTarget) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.clear_property_track(target))

    async def set_modifier_keyframe(self, object_id: int | AsyncObjectHandle, modifier_id: int,
                                     property: ModifierProperty, frame: float, value: PropertyValue,
                                     interpolation: str = "linear") -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.set_modifier_keyframe(
            object_id, modifier_id, property, frame, value, interpolation))

    async def insert_modifier_keyframe(self, object_id: int | AsyncObjectHandle, modifier_id: int,
                                        property: ModifierProperty, frame: float) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.insert_modifier_keyframe(
            object_id, modifier_id, property, frame))

    async def remove_modifier_keyframe(self, object_id: int | AsyncObjectHandle, modifier_id: int,
                                        property: ModifierProperty, frame: float) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.remove_modifier_keyframe(
            object_id, modifier_id, property, frame))

    async def clear_modifier_track(self, object_id: int | AsyncObjectHandle, modifier_id: int,
                                    property: ModifierProperty) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.clear_modifier_track(
            object_id, modifier_id, property))

    async def set_material_keyframe(self, material: str, property: MaterialProperty,
                                     frame: float, value: PropertyValue,
                                     interpolation: str = "linear") -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.set_material_keyframe(
            material, property, frame, value, interpolation))

    async def insert_material_keyframe(self, material: str, property: MaterialProperty,
                                        frame: float) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.insert_material_keyframe(material, property, frame))

    async def remove_material_keyframe(self, material: str, property: MaterialProperty,
                                        frame: float) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.remove_material_keyframe(material, property, frame))

    async def clear_material_track(self, material: str, property: MaterialProperty) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.clear_material_track(material, property))

    async def create_plane(self, name: str = "Plane", width: float = 2.0,
                           length: float | None = None, *, segments_x: int = 1,
                           segments_y: int = 1) -> AsyncObjectHandle:
        """Create a centered +Z XY plane/grid with deterministic UV0."""
        if length is None:
            length = width
        object_id = await self._call_sync(lambda sync: int(sync.create_plane(
            name=name, width=width, length=length,
            segments_x=segments_x, segments_y=segments_y)))
        return self.object_handle(object_id)

    async def create_cylinder(self, name: str = "Cylinder", radius: float = 1.0,
                              depth: float = 2.0, *, segments: int = 32,
                              height_segments: int = 1,
                              capped: bool = True) -> AsyncObjectHandle:
        """Create a centered Z-up cylinder with side/cap UV0 coordinates."""
        object_id = await self._call_sync(lambda sync: int(sync.create_cylinder(
            name=name, radius=radius, depth=depth, segments=segments,
            height_segments=height_segments, capped=capped)))
        return self.object_handle(object_id)

    async def create_uv_sphere(self, name: str = "Sphere", radius: float = 1.0,
                               *, segments: int = 32,
                               rings: int = 16) -> AsyncObjectHandle:
        """Create a centered UV sphere with shared latitude rings."""
        object_id = await self._call_sync(lambda sync: int(sync.create_uv_sphere(
            name=name, radius=radius, segments=segments, rings=rings)))
        return self.object_handle(object_id)

    async def compatibility(self) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.compatibility())

    async def command_registry(self, name: str | None = None,
                               *, include_schemas: bool = False) -> dict[str, Any]:
        return await self._call_sync(
            lambda sync: sync.command_registry(name, include_schemas=include_schemas)
        )

    async def registry(self, name: str | None = None,
                       *, include_schemas: bool = False) -> dict[str, Any]:
        """Discover scene commands and native actions in one inventory."""
        return await self._call_sync(
            lambda sync: sync.registry(name, include_schemas=include_schemas)
        )

    async def action_registry(self, name: str | None = None) -> dict[str, Any]:
        """Discover stable native UI actions and their shared metadata."""
        return await self._call_sync(lambda sync: sync.action_registry(name))

    async def native_action(self, name: str) -> dict[str, Any]:
        """Execute one action in the attached native editor."""
        return await self._call_sync(lambda sync: sync.native_action(name))

    async def batch(self, commands: list[dict[str, Any]], *,
                    dry_run: bool = False) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.batch(commands, dry_run=dry_run))

    async def command(self, command_name: str, /, **args: Any) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.command(command_name, **args))

    async def apply_light_preset(self, preset: LightPreset) -> dict[str, Any]:
        """Apply a world-space deterministic lighting preset."""
        return await self._call_sync(lambda sync: sync.apply_light_preset(preset))

    async def render_start(self, path: str | Path, *,
                           settings: dict[str, Any] | None = None,
                           overwrite: bool = False,
                           frame: float | None = None) -> AsyncRenderJob:
        status = await self._call_sync(lambda sync: sync.render_start(
            path, settings=settings, overwrite=overwrite, frame=frame
        ))
        return AsyncRenderJob(self, status)

    async def render_range_start(self, output_dir: str | Path, *,
                                 start: float | None = None,
                                 end: float | None = None,
                                 step: float = 1.0,
                                 settings: dict[str, Any] | None = None,
                                 overwrite: bool = False, format: str = "png") -> AsyncRenderJob:
        status = await self._call_sync(lambda sync: sync.render_range_start(
            output_dir, start=start, end=end, step=step,
            settings=settings, overwrite=overwrite, format=format
        ))
        return AsyncRenderJob(self, status)

    async def render_job(self, job_id: str) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.render_job(job_id))

    async def cancel_render(self, job_id: str) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.cancel_render(job_id))

    async def wait_render(self, job_id: str, *, poll_interval: float = 0.05,
                          timeout: float | None = None) -> dict[str, Any]:
        """Poll a render job without blocking the event loop."""
        started = asyncio.get_running_loop().time()
        terminal = {"completed", "failed", "cancelled"}
        while True:
            status = await self.render_job(job_id)
            if status.get("state") in terminal:
                return status
            if timeout is not None and asyncio.get_running_loop().time() - started >= timeout:
                raise TimeoutError(f"EZEE render job timed out: {job_id}")
            await asyncio.sleep(max(0.0, poll_interval))

    async def render_subscribe(self) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.render_subscribe())

    async def render_unsubscribe(self) -> dict[str, Any]:
        return await self._call_sync(lambda sync: sync.render_unsubscribe())

    async def poll_events(self) -> list[dict[str, Any]]:
        return await self._call_sync(lambda sync: sync.poll_events())

    def __getattr__(self, name: str) -> Callable[..., Coroutine[Any, Any, Any]]:
        """Async-wrap the existing synchronous convenience API.

        Explicit methods above cover lifecycle and long-running jobs.  All
        ordinary SDK helpers (``create_cube``, ``save``, ``edges``, modifiers,
        animation, and materials) use this same guarded worker-thread path.
        """
        if name.startswith("_"):
            raise AttributeError(name)

        async def invoke(*args: Any, **kwargs: Any) -> Any:
            return await self._call_sync(
                lambda sync: getattr(sync, name)(*args, **kwargs)
            )

        invoke.__name__ = name
        return invoke

    async def __aenter__(self) -> "AsyncClient":
        return await self.connect()

    async def __aexit__(self, *_: Any) -> None:
        await self.close()


__all__ = [
    "AsyncClient", "AsyncCommands", "AsyncObjectHandle", "AsyncRenderJob",
    "ReconnectPolicy",
]
