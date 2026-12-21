"""Generated native editor actions. Run tools/generate_commands.py; do not edit manually."""
from __future__ import annotations

from typing import TYPE_CHECKING, Literal, TypedDict, cast

if TYPE_CHECKING:
    from . import Client


NativeActionName = Literal[
    'ui.add_boolean',
    'ui.repeat_last',
    'ui.freeze_transforms',
    'ui.reset_transforms',
    'ui.detach_faces',
    'ui.attach_objects',
    'ui.create_primitive',
    'ui.fill_holes',
    'ui.triangulate_faces',
    'ui.quadrangulate_faces',
    'ui.knife',
    'ui.dissolve',
    'ui.box_select',
    'ui.lasso_select',
    'ui.circle_select',
    'ui.paint_select',
    'ui.selection_through',
    'ui.crossing_selection',
    'ui.shortest_path',
    'ui.select_all_components',
    'ui.select_no_components',
    'ui.invert_components',
    'ui.grow_components',
    'ui.shrink_components',
    'ui.linked_components',
    'ui.boundary_components',
    'ui.loop_components',
    'ui.ring_components',
    'ui.diagnostics',
    'ui.select',
    'ui.move',
    'ui.rotate',
    'ui.scale',
    'ui.toggle_mode',
    'ui.vertex_mode',
    'ui.edge_mode',
    'ui.face_mode',
    'ui.frame_selected',
    'ui.frame_all',
    'ui.toggle_projection',
    'ui.view_top',
    'ui.view_bottom',
    'ui.view_front',
    'ui.view_back',
    'ui.view_left',
    'ui.view_right',
    'ui.view_camera',
    'ui.view_user',
    'ui.delete',
    'ui.undo',
    'ui.redo',
    'ui.save',
    'ui.extrude',
    'ui.inset',
    'ui.loop_cut',
    'ui.edge_slide',
    'ui.bevel',
    'ui.bridge',
    'ui.weld'
]

ACTION_NAMES: tuple[str, ...] = (
    'ui.add_boolean',
    'ui.repeat_last',
    'ui.freeze_transforms',
    'ui.reset_transforms',
    'ui.detach_faces',
    'ui.attach_objects',
    'ui.create_primitive',
    'ui.fill_holes',
    'ui.triangulate_faces',
    'ui.quadrangulate_faces',
    'ui.knife',
    'ui.dissolve',
    'ui.box_select',
    'ui.lasso_select',
    'ui.circle_select',
    'ui.paint_select',
    'ui.selection_through',
    'ui.crossing_selection',
    'ui.shortest_path',
    'ui.select_all_components',
    'ui.select_no_components',
    'ui.invert_components',
    'ui.grow_components',
    'ui.shrink_components',
    'ui.linked_components',
    'ui.boundary_components',
    'ui.loop_components',
    'ui.ring_components',
    'ui.diagnostics',
    'ui.select',
    'ui.move',
    'ui.rotate',
    'ui.scale',
    'ui.toggle_mode',
    'ui.vertex_mode',
    'ui.edge_mode',
    'ui.face_mode',
    'ui.frame_selected',
    'ui.frame_all',
    'ui.toggle_projection',
    'ui.view_top',
    'ui.view_bottom',
    'ui.view_front',
    'ui.view_back',
    'ui.view_left',
    'ui.view_right',
    'ui.view_camera',
    'ui.view_user',
    'ui.delete',
    'ui.undo',
    'ui.redo',
    'ui.save',
    'ui.extrude',
    'ui.inset',
    'ui.loop_cut',
    'ui.edge_slide',
    'ui.bevel',
    'ui.bridge',
    'ui.weld',
)


class NativeActionResultRequired(TypedDict):
    action: str
    result: str
    project_id: str
    revision: int


class NativeActionResult(NativeActionResultRequired, total=False):
    status: str
    digest: str
    revision_changed: bool


class Actions:
    """Complete generated native-action facade for a live editor bridge."""

    def __init__(self, client: Client):
        self._client = client

    def ui_add_boolean(self) -> NativeActionResult:
        """Choose a live operand and union, intersection or difference Version 1.
        See docs/MODELING_BOOLEAN.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.add_boolean'))

    def ui_repeat_last(self) -> NativeActionResult:
        """Repeat the last successful repeatable modeling operation using the current selection Version 1.
        See docs/REPEAT_LAST_OPERATION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.repeat_last'))

    def ui_freeze_transforms(self) -> NativeActionResult:
        """Preview moving the current object pose into a final non-destructive Transform modifier Version 1.
        See docs/TRANSFORM_FREEZE_RESET.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.freeze_transforms'))

    def ui_reset_transforms(self) -> NativeActionResult:
        """Preview resetting the object transform to identity without changing the source or modifier stack Version 1.
        See docs/TRANSFORM_FREEZE_RESET.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.reset_transforms'))

    def ui_detach_faces(self) -> NativeActionResult:
        """Preview moving or copying selected source faces into a new object Version 1.
        See docs/MODELING_OBJECT_COMBINE.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.detach_faces'))

    def ui_attach_objects(self) -> NativeActionResult:
        """Preview combining explicit source objects into the active target Version 1.
        See docs/MODELING_OBJECT_COMBINE.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.attach_objects'))

    def ui_create_primitive(self) -> NativeActionResult:
        """Open dimensions and segment controls for a cube, plane, cylinder or UV sphere Version 1.
        See docs/MODELING_PRIMITIVES.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.create_primitive'))

    def ui_fill_holes(self) -> NativeActionResult:
        """Preview caps on complete selected planar boundary loops Version 1.
        See docs/MODELING_TOPOLOGY.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.fill_holes'))

    def ui_triangulate_faces(self) -> NativeActionResult:
        """Preview source face triangulation while preserving corner attributes Version 1.
        See docs/MODELING_TOPOLOGY.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.triangulate_faces'))

    def ui_quadrangulate_faces(self) -> NativeActionResult:
        """Preview pairing compatible source triangles into planar quads while preserving seams Version 1.
        See docs/MODELING_QUADRANGULATE.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.quadrangulate_faces'))

    def ui_knife(self) -> NativeActionResult:
        """Draw source-boundary cuts with a disposable preview before applying Version 1.
        See docs/MODELING_KNIFE.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.knife'))

    def ui_dissolve(self) -> NativeActionResult:
        """Preview merging compatible planar source face regions while preserving their surface Version 1.
        See docs/MODELING_DISSOLVE.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.dissolve'))

    def ui_box_select(self) -> NativeActionResult:
        """Select components enclosed by a viewport rectangle Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.box_select'))

    def ui_lasso_select(self) -> NativeActionResult:
        """Select source components enclosed by a freehand viewport polygon Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.lasso_select'))

    def ui_circle_select(self) -> NativeActionResult:
        """Select source components with a circular viewport region Version 1.
        See docs/MODELING_SELECTION_CIRCLE.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.circle_select'))

    def ui_paint_select(self) -> NativeActionResult:
        """Continuously brush-select source components in the viewport Version 1.
        See docs/MODELING_SELECTION_PAINT.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.paint_select'))

    def ui_selection_through(self) -> NativeActionResult:
        """Include occluded source components in box or lasso selection Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.selection_through'))

    def ui_crossing_selection(self) -> NativeActionResult:
        """Toggle rectangle selection between enclosed and touched components Version 1.
        See docs/MODELING_SELECTION_CROSSING.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.crossing_selection'))

    def ui_shortest_path(self) -> NativeActionResult:
        """Select the fewest-hop path between exactly two selected vertices or edges Version 1.
        See docs/MODELING_SELECTION_SHORTEST_PATH.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.shortest_path'))

    def ui_select_all_components(self) -> NativeActionResult:
        """Select every source component in the active mode Version 1.
        See docs/MODELING_SELECTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.select_all_components'))

    def ui_select_no_components(self) -> NativeActionResult:
        """Clear the active component selection Version 1.
        See docs/MODELING_SELECTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.select_no_components'))

    def ui_invert_components(self) -> NativeActionResult:
        """Invert the active source component selection Version 1.
        See docs/MODELING_SELECTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.invert_components'))

    def ui_grow_components(self) -> NativeActionResult:
        """Add adjacent source components Version 1.
        See docs/MODELING_SELECTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.grow_components'))

    def ui_shrink_components(self) -> NativeActionResult:
        """Keep only source components surrounded by the selection Version 1.
        See docs/MODELING_SELECTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.shrink_components'))

    def ui_linked_components(self) -> NativeActionResult:
        """Select the connected source component region Version 1.
        See docs/MODELING_SELECTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.linked_components'))

    def ui_boundary_components(self) -> NativeActionResult:
        """Select connected open boundary edges Version 1.
        See docs/MODELING_SELECTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.boundary_components'))

    def ui_loop_components(self) -> NativeActionResult:
        """Select a quad edge loop from the current edge seeds Version 1.
        See docs/MODELING_SELECTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.loop_components'))

    def ui_ring_components(self) -> NativeActionResult:
        """Select opposite edges across quad faces Version 1.
        See docs/MODELING_SELECTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.ring_components'))

    def ui_diagnostics(self) -> NativeActionResult:
        """Inspect topology findings and select affected source components Version 1.
        See docs/MESH_DIAGNOSTICS.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.diagnostics'))

    def ui_select(self) -> NativeActionResult:
        """Select objects or components Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.select'))

    def ui_move(self) -> NativeActionResult:
        """Move the active object or selected components Version 1.
        See docs/MODELING_TRANSFORMS.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.move'))

    def ui_rotate(self) -> NativeActionResult:
        """Rotate the active object or selected components Version 1.
        See docs/MODELING_TRANSFORMS.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.rotate'))

    def ui_scale(self) -> NativeActionResult:
        """Scale the active object or selected components Version 1.
        See docs/MODELING_TRANSFORMS.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.scale'))

    def ui_toggle_mode(self) -> NativeActionResult:
        """Switch object and component editing Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.toggle_mode'))

    def ui_vertex_mode(self) -> NativeActionResult:
        """Select vertices Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.vertex_mode'))

    def ui_edge_mode(self) -> NativeActionResult:
        """Select edges Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.edge_mode'))

    def ui_face_mode(self) -> NativeActionResult:
        """Select faces Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.face_mode'))

    def ui_frame_selected(self) -> NativeActionResult:
        """Frame the active selection Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.frame_selected'))

    def ui_frame_all(self) -> NativeActionResult:
        """Frame every visible object Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.frame_all'))

    def ui_toggle_projection(self) -> NativeActionResult:
        """Switch viewport projection Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.toggle_projection'))

    def ui_view_top(self) -> NativeActionResult:
        """Show the top orthographic view Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.view_top'))

    def ui_view_bottom(self) -> NativeActionResult:
        """Show the bottom orthographic view Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.view_bottom'))

    def ui_view_front(self) -> NativeActionResult:
        """Show the front orthographic view Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.view_front'))

    def ui_view_back(self) -> NativeActionResult:
        """Show the back orthographic view Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.view_back'))

    def ui_view_left(self) -> NativeActionResult:
        """Show the left orthographic view Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.view_left'))

    def ui_view_right(self) -> NativeActionResult:
        """Show the right orthographic view Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.view_right'))

    def ui_view_camera(self) -> NativeActionResult:
        """Match the saved render camera Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.view_camera'))

    def ui_view_user(self) -> NativeActionResult:
        """Restore the previous orbit view Version 1.
        See docs/VIEWPORT_INTERACTION.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.view_user'))

    def ui_delete(self) -> NativeActionResult:
        """Delete the selected object or components Version 1.
        See docs/MODELING_DELETE.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.delete'))

    def ui_undo(self) -> NativeActionResult:
        """Undo the last committed edit Version 1.
        See docs/COMMAND_LOG.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.undo'))

    def ui_redo(self) -> NativeActionResult:
        """Redo the last undone edit Version 1.
        See docs/COMMAND_LOG.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.redo'))

    def ui_save(self) -> NativeActionResult:
        """Save the current project Version 1.
        See docs/AGENT_API.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.save'))

    def ui_extrude(self) -> NativeActionResult:
        """Extrude the active face selection Version 1.
        See docs/MODELING_LOOP_CUT.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.extrude'))

    def ui_inset(self) -> NativeActionResult:
        """Inset the active face selection Version 1.
        See docs/AGENT_API.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.inset'))

    def ui_loop_cut(self) -> NativeActionResult:
        """Cut a quad strip from one seed edge Version 1.
        See docs/MODELING_LOOP_CUT.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.loop_cut'))

    def ui_edge_slide(self) -> NativeActionResult:
        """Preview moving existing edge loops or boundary-ended chains along adjacent quad rails Version 1.
        See docs/MODELING_EDGE_SLIDE.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.edge_slide'))

    def ui_bevel(self) -> NativeActionResult:
        """Chamfer the active component selection Version 1.
        See docs/MODELING_BEVEL.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.bevel'))

    def ui_bridge(self) -> NativeActionResult:
        """Preview a bridge between two selected boundary loops Version 1.
        See docs/MODELING_BRIDGE.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.bridge'))

    def ui_weld(self) -> NativeActionResult:
        """Preview merging selected source vertices within a distance Version 1.
        See docs/MODELING_DELETE.md. Requires ``Client(bridge=...)``."""
        return cast(NativeActionResult, self._client.native_action('ui.weld'))
