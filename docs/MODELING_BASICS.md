# Model a cube with four tools

Start with **New** and keep the original cube selected. This exercise rounds one vertical edge, raises the top, makes a narrow rim around it, then cuts a loop through the side. The starting cube is object **1**, with **8 vertices and 6 faces**. Deleting and recreating it changes the component IDs. Use a separate new project for each route below.

## At the keyboard and in the viewport

Choose your preset in **Keymap**. With the pointer over the viewport and no text field active, switch to the indicated component mode. Click a component to replace the selection. If a face is hidden or an edge is hard to pick, use the **Face N** or **Edge A/B** checkboxes in Properties; only the specified component should be selected. The table gives the matching Rust command name; the [seven-command recipe](../examples/four-tool-cube.json) includes the selections and exact arguments.

| Step | Select and operate | Same edit via API (object 1) | After Apply: vertices / faces |
| --- | --- | --- | --- |
| 1. Bevel | In Edge mode select **2/6**, the front vertical edge. Open **Bevel selection**. Set width **0.1 m**, segments **4**, profile **0.5**. | `mesh.bevel_edges`, `edges=[{"from":2,"to":6}]`, `width=0.1`, `segments=4`, `profile=0.5` | **16 / 10** |
| 2. Extrude | In Face mode select **47**, the top face after bevel. Open **Extrude**. Move **0.4 m** along its normal. | `mesh.extrude`, `face_ids=[47]`, `distance=0.4` | **24 / 18** |
| 3. Inset | Keep the new cap (**67**) selected. Open **Inset**, choose individual mode, and enter **0.0152 m**. A larger inset may be refused where the rim would intersect itself. | `mesh.inset`, `face_ids=[67]`, `amount=0.0152` | **32 / 26** |
| 4. Loop cut | Switch to Edge mode. Select the original side edge **1/5**. Open **Insert loop**, choose **one cut**, position **0.5** (center). | `mesh.loop_cut`, `edge={"from":1,"to":5}`, `position=0.5` | **40 / 34** |

Leave other settings at their defaults. On each row inspect the preview, then click **Apply** before moving on. To try cancellation, press **Escape** while a preview is open: the mesh should still have the counts from the preceding row. Reopen the tool to continue.

| Shipped preset | Edge / Face mode | Bevel | Extrude | Inset | Loop cut |
| --- | --- | --- | --- | --- | --- |
| 3ds Max | `2` / `4` | `Ctrl+B` | Operation panel | Operation panel | `Ctrl+R` |
| Blender | `2` / `3` | `Ctrl+B` | `E` | `I` | `Ctrl+R` |
| Maya | `F10` / `F11` | `Ctrl+B` | `Ctrl+E` | Operation panel | `Ctrl+R` |

These are EZEE's preset defaults. The operation controls in Properties are also available if you customized a shortcut. In the editor, Undo reverses selection changes as well as geometry. Watch the component counts as you step back; returning to the original cube can take more than four Undo clicks.

For another hands-on exercise, open one of the [three editable lesson projects](../examples/LEARNING_PROJECTS.md) and take it one operation further.

## Run the same edits from PowerShell

From the repository root, set `$env:EZEE_BINARY` to your `ezee.exe` path. Create a **new** output file in the current folder. `run` edits that project and groups the recipe as a batch, so its Undo history can differ from the interactive exercise.

```powershell
$scene = "four-tool-$([guid]::NewGuid()).ezee"
& $env:EZEE_BINARY new $scene
& $env:EZEE_BINARY run $scene examples/four-tool-cube.json
& $env:EZEE_BINARY inspect $scene
```

## Run one edit at a time from Python

Set `$env:PYTHONPATH = "python"` in the same shell. Run this Python from the repository root. It creates a separate scene, prints the counts after each edit, and saves the result for inspection in the editor.

```python
import json, os, subprocess, uuid
from pathlib import Path
from ezee import Client

scene = Path(f"four-tool-sdk-{uuid.uuid4()}.ezee")
subprocess.run([os.environ["EZEE_BINARY"], "new", scene], check=True)
steps = json.loads(Path("examples/four-tool-cube.json").read_text())
with Client(project=scene) as app:
    for step in steps:
        name = step["command"]
        app.command(name, **step["args"])
        if not name.startswith("mesh.select_"):
            mesh = app.summary(target="source")["mesh"]
            print(name, mesh["vertices"], mesh["faces"])
    print(app.inspect()["digest"])
    app.save(scene)
```

With this exact recipe the final content digest is `7ae15481dec9453764d7c5561071525646963cf6b127b6d75fccfd896f3cfda0`. On December 8, 2026, all four SDK post-edit digests matched the [recorded native Blender session](acceptance/BLENDER_SHORTCUT_TIMING_20261208.md). The saved Python and batch CLI projects both reopened with that final digest. This comparison covers the document and selection; the [native three-preset run](acceptance/PROFILE_MODELING_MATRIX_20261208.md) separately verified the preview, Apply and Undo routes. Its numeric scope is documented there.
