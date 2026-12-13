# Rhino 9 native SubD parity, Windows

This checklist supersedes catalog presence as the acceptance criterion for SubD. It compares documented behavior, not source code. Do not treat a Rhino-style alias, a baked mesh, a platform-specific backend command, or an automatic fallback as native parity. External Grasshopper plug-ins are outside scope. Where a release is relevant, verify Rhino 8 separately rather than assuming all Rhino 9 options exist there.

References: [SubD Tools toolbar](https://docs.mcneel.com/rhino/9/help/en-us/toolbarmap/subd_tools_toolbar.htm), [Rhino 8 toolbar](https://docs.mcneel.com/rhino/8/help/en-us/toolbarmap/subd_tools_toolbar.htm), [What's new in Rhino 9](https://docs.mcneel.com/rhino/9/help/en-us/commandlist/newinrhino9.htm), [Sub-object selection](https://docs.mcneel.com/rhino/9/help/en-us/popup_actions/select_objects.htm).

## Workflow gate

For each row: exercise the documented preselection and post-selection, distinguish a selected edge/face/point from a rendered triangle, check preview/confirm/cancel and option values, and compare the output and undo/reopen state. Test on simple geometry before resuming a building. The Harbin Opera House acceptance issue is separate and remains open.

| Workflow / native commands | Implemented scope in TOMO3D | Not yet verified or implemented |
|---|---|---|
| Ctrl+Shift picks; `ToggleSubDFaceEdgeVertex` | Visible cage point, edge and face identity in box/smooth display; click accumulation; Ctrl+Shift+Alt single-click removal is a temporary TOMO gesture, not a Rhino parity claim; explicit face/edge/point filter cycle | Window/crossing of components, native deselection gestures, double-click chain picks, occlusion-choice menu and soft-selection overlays |
| `Crease`, `RemoveCrease` | Hard crease on picked actual cage edges across SubD objects; object-safe post-selection and Enter; does not guess a default face | Hard vertex creases and mesh unweld/weld |
| `CreaseSubDEdge` / `SubDCrease` ([Rhino 9](https://docs.mcneel.com/rhino/9/help/en-us/commands/creasesubdedge.htm)) | Constant 0–100% soft weight on specified authored internal edges; modeless preview, Apply/Cancel and project save/reopen; 100% is not a hard crease | Per-edge labels and direct manipulation; weight gradient UI (kernel only); native Rhino geometry comparison and remaining workflow options |
| `DeleteFaces`, Delete key | Removes the picked cage faces and preserves surviving creases; Delete does not delete the whole object when cage faces are picked | Mesh/solid parity, multi-face loop shortcuts, Blender/native Rhino comparisons |
| `InsertEdge` | One picked seed edge, full quad ring, proportional offset, preserves creases | Loop, BothSides, Range, Absolute, interactive offset preview and click |
| `Fill` | SingleFace on one fully picked convex naked SubD boundary loop, leaves other holes alone | Double-click to pick loop; concave, Automatic, TriangleFan, Triangulated, ordinary mesh workflow |
| `ToggleSubDDisplay`, Tab, `ExtractControlPolygon`, `ExtractRenderMesh` | Global smooth/box operation; extracts separate cage-based or smooth triangle meshes without replacing the SubD | Direction-lock during interactive picks; quad control-mesh interchange and full render-mesh density/options parity |
| Single SubD face, append; SubDBox / Plane / Cone / Cylinder / Sphere / Ellipsoid / TruncatedCone / Torus | Existing selected primitives, not one-to-one evidence | Native append selection, primitive pick order/options, BothSides, missing primitives and version differences |
| `LoftSubD` ([Rhino 9](https://docs.mcneel.com/rhino/9/help/en-us/commands/loftsubd.htm)) | Ordered pre-/post-selection of real scene curves; flip and closed-profile seam adjustment; optional longitudinal closure, divisions and resampling; preview before committing an editable cage | Native Rhino seam handles and curve chaining; native curve interpolation/density and remaining options; compare against Rhino geometry |
| `Revolve`, `Sweep1SubD`, `Sweep2SubD`, `MultiPipe` | Existing sweep and pipe helpers; not parity | Pick sequence, surface/material parity, ordered dual rails, previews and options |
| `SelEdgeLoop`, `SelEdgeRing` | Real control edges as seeds; temporary highlight, Enter accepts and Escape cancels, conservatively stopping ambiguous branches | Native Rhino shortcut and pole behavior; group highlights in all native prompts |
| `SelFaceLoop` | An authored shared edge seeds an ordered adjacent-quad face loop; temporary preview, Enter and Esc preserve the original geometry. | Native pole and irregular fan behavior. |
| `SelSubDEdges`, `SelFacesToBoundary`, `InvertSubObjects`, filters/brush/named selections | Shared cage identity is the prerequisite | Boundary and edge-kind filters, face packing selection, Rhino 9 inversion behavior |
| `Bridge` | Two equal naked edge chains, one segment. Join=Yes merges compatible cages atomically; Join=No between distinct cages creates an independent editable bridge in the first input’s material and leaves both inputs unchanged. Both paths preserve applicable edge tags. | Face groups, seam/direction preview, Segments > 1, Straightness and comparison with installed Rhino. |
| `MatchSubD` | Positions only, via explicit authored boundary chains with equal edge counts; preview/confirm/cancel. Reports sampled smooth gap without implying a seamless limit surface. | Native tangent/curvature continuity and remaining options; compare with installed Rhino. |
| `Knife` | Select one SubD, click opposite crossings of an open quad strip in box display; preview preserves both sides, Save writes only committed geometry, one Undo restores the cage. | Freehand projected cut, all-through, vertex/corner, branching and closed-strip modes. |
| `ToNURBS` | No fallback to unrelated canned geometry edits. | Actual NURBS output. |
| `ExpandSubDEdges`, `Bevel`, `InsertPoint`, `Inset`, `Stitch`, `Subdivide`, `SpinSubDEdge`, `Slide` | Existing approximations in some paths are not accepted | Native selection scope, ordered options and geometries, component previews, edge rewiring vs. mere point moves |
| `ExtrudeSubD`, `OffsetSubD`, Gumball and transforms | Core exists in some paths; not accepted | Native component motion/direction and copy, display cage synchronization after whole-object transforms, history, locked and mixed selections |
| `Reflect`, `Radiate`, `RadiateFind`, `RemoveSymmetry` | Not accepted | Persistent symmetry and synchronized editing, rather than creating only independent copies |
| `PackSubDFaces`, `SetPerFaceColorByFacePack`, `RemovePerFaceColors`, `MergeFaces`, `MergeCoplanarFace`, `MergeAllCoplanarFaces` | Not accepted | Actual topology and material grouping; no centroid shrinking or dummy strips |
| `InflateCrv`, `QuadRemesh`, `RepairSubD`, `ToSubD`, `SubDFromMesh`, `ToSubDCrv`, `ToNurbsCrv`, `SelSubDCrv` | Existing conversions vary; not accepted | True native output and shape/options, repair scope, import policy distinct from mesh conversion, compatible curve type and controls |

TOMO3D's `SubDSeams` and `RecessedSite` are useful TOMO3D extensions and do not count toward Rhino native parity.
