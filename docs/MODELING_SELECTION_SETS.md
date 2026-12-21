# Named component selections

EZEE stores repeatable source-component selections as named selection sets.
Each set belongs to one object and contains exactly one non-empty component
kind: vertices, canonical edges, or faces. IDs are stable object-local source
IDs, so agents can save a region once and recall it without depending on mesh
array order.

## Python

```python
from ezee import Client

with Client(binary="target/debug/ezee.exe") as app:
    cube = app.create_cube("Handle")
    app.select_faces(cube, [10])
    app.save_selection_set("front-cap")
    app.clear_selection()
    app.apply_selection_set("front-cap")
    print(app.selection_sets())
    app.delete_selection_set("front-cap")
```

`selection_sets()` is read-only and returns a deterministic object keyed by
name. The generated `app.commands` methods are
`selection_save_set`, `selection_apply_set`, and `selection_delete_set`.
MCP clients can read the same data with `ezee_selection_sets` and write through
`ezee_execute` using the three versioned selection commands.

## Safety and topology edits

Saving replaces an existing name in one undoable transaction. Applying a set
validates that its object and every source ID still exist; stale sets fail
without changing the live selection. A topology edit that retires any member
removes that set atomically, avoiding a partial or silently retargeted edit.
Undo and redo restore the set exactly, and sets are persisted in native project
schema 14. Projects from schemas 1–13 migrate with an empty set map.

Named sets are source selections. Evaluated modifier IDs are not valid set
members; rediscover source IDs after applying a destructive modifier or other
topology-changing operation.
