# Native Blender modeling on the shortcut-fixed release — 2026-12-08

Retained release editor `6be807a4f4c2e3818004ba4149feedd8b64a1141f6dac0d71b978b42094b58b2`, fresh Blender settings and test project `45fd30de-e37b-48d1-9ce5-49895cf0e358`. The editor showed **Blender** in its preset selector and status bar. The Windows test operator used the pointer and keyboard; the authenticated bridge only sampled the source and journal. Individual samples are in `artifacts/native-profile-release-20261208/`.

| Input and visible draft | Committed vertex/face count before Apply | After Apply |
| --- | --- | --- |
| Properties **Edge**; click front edge 2–6; **Ctrl+B** → **Bevel selection**, preview **16 / 10** | 8 / 6 | 16 / 10 |
| Click top face 47; **E** → **Extrude**, preview **24 / 18** | 16 / 10 | 24 / 18 |
| **I** on cap 67 → **Inset**; 0.20 m was refused. Click Amount, enter **0.0152**; preview **32 / 26** | 24 / 18 | 32 / 26 |
| Properties **Edge**; click side edge 1–5; **Ctrl+R** → **Loop cut**, preview **40 / 34** | 32 / 26 | 40 / 34 |

The final modeled digest was `7ae15481dec9453764d7c5561071525646963cf6b127b6d75fccfd896f3cfda0`. Eight native toolbar Undo clicks reversed the four edits and four selection changes. The sampler observed each revision from 10 to 17. At the end the source was 8 vertices / 6 faces, cube 1 active and no components selected, with original content digest `de69f10424303f09b277c9c36542fa72c036c6787e85eda5011264320b7170a7`.

[Final source and complete journal](../../artifacts/native-profile-release-20261208/blender-final.json) · [Eight independently sampled Undo revisions](../../artifacts/native-profile-release-20261208/blender-undo-observed.json). The journal-only oracle accepts the ordered four edits and inverse digests. The original full revision-1 snapshot was not retained from this hand-driven run; it is not presented as a complete oracle matrix record. The numeric `2` key did not visibly enter Edge mode in two initial attempts; the Properties control worked. This report demonstrates the Bevel, Extrude, Inset and Loop Cut shortcuts and matching geometry, not every component mode hotkey.
