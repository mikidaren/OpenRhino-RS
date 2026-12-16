# Workspace layout preferences: narrow prototype

The controls selector is not yet a Blender-style workspace manager. This note records the current behavior and the smallest independent preference experiment. The pure schema is in `apps/desktop/src/app/workspaceLayoutPreference.ts`. The independent App prototype is enabled only when built with `VITE_TOMO_WORKSPACE_LAYOUT_PREFS=1`; omission keeps old behavior and does not read or write the new key. No public rollout is implied.

## Current boundaries

| Workbench surface | Existing authority | What a controls switch does today |
| --- | --- | --- |
| Rhino / SketchUp controls | `rhino/interactionPreference.ts`, `tomo3d.viewportInteraction.v1` | Changes navigation, keyboard policy, chrome and toolbar family. The profile generation retires the affected switches' pending tools, not the document. |
| Main 3D / Split / Blueprint layout | `App.tsx`, `app/layoutPreference.ts`, shared `tomo.workbench.layout.v1` | One explicit choice is remembered across both controls families. Splitting between model and graph in Rhino therefore also changes what opens in SketchUp. Import/Open/commands can change the live layout without overwriting this legacy choice. |
| Splitter ratio | `App.tsx` `splitRatio` | Shared in memory across both modes, resets to `0.68` on refresh, keyboard/mode changes do not create CAD history. The actual handle clamps to `0.18–0.82`. |
| Rhino ribbon tab / SketchUp disclosure state | App-owned `ribbonTab`; App-owned tray pin/open/expanded/dismissed sections | The root state normally survives an in-page round trip, but not a reload. Opening a dismissed tray via its trigger restores hidden headings. The materials Select/Edit tab and palette collection are inside the mounted tray and reset when it unmounts. This is not a safe way to preserve pending edits or brushes. |
| Right-hand inspector and dock tab | Shared `rightDockOpen` / `dockTab`; SketchUp Layers/Properties uses `openSketchUpLegacyDock` | SketchUp's fallback inspector can overwrite the tab or open state that Rhino returns to. Separate improvement; do not store it in this first slice. |
| Toolbar and section ordering | `RhinoToolbars.tsx`, `rhino/toolbarConfig.ts`, `SketchupToolStrip.tsx`, `SketchUpTray.tsx` | Fixed source ordering. There is no user-customizable arrangement to save or promise. |
| Single/4View, camera and selection | App `viewportLayout`, camera preset and selection; `Viewport3D` owns live camera/target | Shared across controls changes and not a profile card. The viewport normally stays mounted when at least one 3D layout is shown. Blueprint-only actually unmounts it; returning from Blueprint-only is not covered by the same renderer/camera identity guarantee. |

## Schema and scope

One browser-local key, `tomo3d.workspace-layout.v1`:

```json
{ "version": 1, "profiles": { "rhino": { "mode": "split", "ratio": 0.56 }, "sketchup": { "mode": "viewport" } } }
```

Cards and their fields are sparse. Missing fields inherit the current live layout/ratio supplied by the host, including legacy startup behavior. Do not initialize everyone to 3D and do not copy one profile's choice into the other's card merely because of a mode switch. Store the new normalized record with a single explicit write. An unavailable store leaves the current live choice usable. Unknown fields/versions and invalid values do not enter the UI state.

Only an explicit 3D/Split chooser action or the committed edge of a user splitter change records a preference. An import, command, Open, example, or reference reveal can change the live layout without recording it. Blueprint-only remains a possible direct choice under existing workbench behavior, but is never set by restoring a remembered profile. Neither this store nor its transition reducer owns profile generation, camera/target, CPlane, model IDs, selection, tools, document session or Undo. The separate controls generation continues to handle stale interaction gestures.

The App integration should reuse its existing explicit layout chooser and splitter commit boundaries (not high-frequency pointer preview) and apply the target card on an actual controls transition only. Keep the renderer mounted for supported 3D↔Split switches and do not refit or restore the camera merely because the pane dimensions changed. The App prototype deliberately wires only the real 3D/Split segment, completed splitter releases that moved, and actual Controls transitions. Blueprint-only and the existing double-click reset are not stored in the new cards; automatic reveals and legacy other paths are unchanged. It does not hook external layout-storage changes to live rendering or override another open workbench mid-gesture. CPU host tests cover the storage and event boundary; the real-browser checklist below is still pending.

## Shortest real-workbench acceptance after wiring

1. Open a synthetic model, select one named part and pan away from the fitted camera. In Rhino choose Split and commit a visibly non-default ratio. Switch to SketchUp for the first time: it inherits the live layout. Explicitly choose 3D there, then switch back and forth. Rhino returns to its own ratio and SketchUp to 3D. The same Canvas node, camera target, CPlane and selected part remain; verify an actual pick in each resized viewport using current coordinates, not fixed pixel fractions.
2. Cause one actual auto-reveal, such as a supported CAD import or reference/graph command, in a safe synthetic source. Inspect that the preference record was not written. Switch away and return: the explicit card, not the one-off reveal, is restored. Only the intentional import may write geometry; profile switches must not create an Undo item. Compare the model before and after the plain round trip and verify no camera reset.
3. Reload with both cards present, with one card absent, and with denied storage. Restore the active stored card when valid; otherwise keep the existing live startup choice. Existing Blueprint-only should not be induced by restoring a card. No new tools, toolbar ordering UI, or dock controls are introduced by this slice.
