# Multi-object selection

Object-mode selection is persisted separately from component selection. The
`Scene` keeps a sorted, duplicate-free `selected_objects` list and one
`active_object` focus. Component operations continue to edit only the active
object, while object-mode commands can preserve several selected objects for
future transform and modifier workflows.

Agents and native adapters use `scene.select_objects`:

```json
{
  "command": "scene.select_objects",
  "args": {
    "object_ids": [3, 1],
    "operation": "replace",
    "active_object": 1
  }
}
```

`replace`, `add`, and `subtract` are deterministic. IDs are validated before
the selection changes, duplicates are rejected, and an active object must be
part of an add/replace request. Subtracting the active object chooses the
highest remaining stable ID; subtracting the final object clears component
selection as well. Every successful change is one undoable transaction and is
included in save/reopen, digest, and command-log replay.

This slice establishes the persisted selection model and command contract.
Transform, modifier, and component-edit commands still operate on one active
object until their multi-object semantics are explicitly implemented.
