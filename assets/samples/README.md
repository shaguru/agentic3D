# Starter scenes

Open either `.ezee` file in EZEE and use **Save As** for your edits. Both scenes include their materials, lights and camera. No textures, downloads or plug-ins are required.

| Project | Try it |
| --- | --- |
| [Studio enclosure](studio-enclosure.ezee) · [render](studio-enclosure.png) | Select the teal enclosure and change its Bevel width. The lid is a separate mesh with an inset and recessed top. Compare the painted body and brushed lid under the same lights. |
| [Twist column](twist-column.ezee) · [render](twist-column.png) | Scrub from frame 0 to 24 to twist the four-sided copper column. Inspect the editable source and the keyed angle in its Simple Deform modifier. The file opens at frame 18. |

**Provenance and redistribution:** The EZEE 3D contributors created the geometry, materials, lighting, animation, and preview images procedurally for this project. They are distributed under the repository's [MIT license](../../LICENSE); include its copyright and permission notice when redistributing. There are no third-party asset dependencies.

To reproduce both samples using the included Python SDK, run `python assets/samples/generate.py --binary path/to/ezee.exe --output path/to/new-folder` from the checkout. The generator checks the saved content digest after reopen, verifies the twist changes geometry between its keyed frames, and renders both previews. New projects have new UUIDs; the geometry and render settings are deterministic.
