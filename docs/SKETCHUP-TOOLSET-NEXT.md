# SketchUp toolset: next interaction candidates

[#579](https://github.com/mikidaren/OpenRhino-RS/pull/579) preserves the
native slot order documented in the [Windows Quick Reference](https://download.sketchup.com/QRC2025/HC-QRC2025-en-SU-Windows.pdf).
A slot is not considered implemented just because the command catalog lists
something with the same name.

| Slot | Existing TOMO3D behavior | What would count as a real tool |
| --- | --- | --- |
| Paint Bucket | Materials panel, viewport eyedropper, normal per-object RGB/PBR and undo | Explicit one-object arm, a fresh unobstructed front hit, no selection fallback, preserve sampled surface settings. The current project format has no persistent per-face material IDs. |
| Lasso | Coordinate-oriented command; normal viewport selection and drag box | Actual viewport stroke, one pointer owner, defined open/close and crossing rules, no selection changes on Escape. Do not relabel the coordinate command as a freehand tool. |
| Eraser | Delete acts on the existing selection | Fresh authored target or edge, visible protection rules, and undo. Do not put a bare Delete command on a tool that appears to erase where clicked. |
| Center Arc / 3-Point Arc | The interactive Arc supports center-first or start/end/through; center construction is currently world-XY-oriented | Start the correct pick sequence without accidentally taking the typed numeric path; prove on a supported construction plane. No claim of arbitrary CPlane support before that proof. |
| Offset | Existing tested XY rectangle/polyline offset, with a signed typed distance and the original kept | A clearly named curve-only interaction may reuse it. A SketchUp-style interactive face/loop offset is a separate path, not the curve command. |
| Pan / Zoom Window / Previous View | Shift+middle drag pans, wheel zooms, and actual fit-to-selection/all exists; view presets work | Click-to-arm controls need the real viewport gesture state and visual feedback. Previous View needs actual viewport camera history, not a command-local log or a preset unrelated to the last gesture. |
| Follow Me | Selected curve and rail sweep exists, distinct from a SketchUp face following a path | Authoritatively bind a supported face and a single continuous path, preview, and commit once. Do not use scene-order guesses. |

Unknown reference icons and external model libraries are not part of this
native tool backlog. A matching glyph is not evidence that an external
extension is present or supported.
