# Three editable modeling lessons

Each project opens just before one modeling decision. Open a `.ezee` file from the table, use **Save As** to work on your own copy, and try the edit. These are the same meshes and stable component IDs used in the [full modeling exercises](../docs/MODELING_WORKFLOWS.md). In Face mode you can click in the viewport or use the numbered face checkboxes in Properties.

| Open this project | Try this edit | What to look for after Apply |
| --- | --- | --- |
| [Inset the enclosure](lesson-beveled-prop.ezee) | A box already has rounded edges. Select only top face **378** and inset by **0.16 m**. | A flat rim surrounds the new top face; the rounded outside profile stays intact. **76 vertices / 54 faces.** |
| [Extend the handle](lesson-handle.ezee) | Select end caps **315** and **364**. Extrude **individually**, **0.18 m** along each face normal. | The two axles extend outward from opposite ends. **216 vertices / 194 faces.** |
| [Give the chair four legs](lesson-chair.ezee) | Select underside faces **67, 69, 73, 75**. Extrude **individually**, **0.8 m**, using the explicit direction **(0, 0, -1)**. | Four separate legs extend below the seat. **48 vertices / 46 faces.** |

To compare against the command version, open the [prop](modeling-fixtures/beveled-prop.json), [handle](modeling-fixtures/handle.json), or [chair](modeling-fixtures/chair.json) recipe. Numbering from 1, commands **6–7**, **8–9**, and **19–20** respectively are the selection and edit for these lessons. Continue the rest of a recipe to finish the prop, or change a value and compare its silhouette.

From the repository root, point `$env:EZEE_BINARY` at `ezee.exe` and set `$env:PYTHONPATH = "python"`. Run `python examples/learning_projects.py --check` to regenerate each starting state in memory, reopen each supplied project, and solve the exercise against the frozen geometry and content digests. It never saves changes to the supplied files. To create your own copies from the recipes, run `python examples/learning_projects.py --output my-lessons` with a new folder. Independent copies have new project IDs and identical starting content.
