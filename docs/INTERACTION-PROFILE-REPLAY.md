# Viewport interaction profile replay

Scope: mouse navigation and focused keyboard tools in the model viewport. Switching presets must not
convert geometry, select another kernel, or import a file. Passing the mouse checks alone
does not certify keyboard tools, SKP decoding or face healing.

Choose the preset under **Options → Modeling Aids → Viewport navigation**.
Rhino is the default. SketchUp changes navigation and how tools start in the focused viewport.
Both presets share the same modeling kernel, command registry and command-line aliases.

Use a clean browser profile with storage enabled. Record commit, browser and
OS, then use an asymmetric box and a separate line in Perspective. Save as A.
For each drag, start on empty grid, move about 100 px diagonally and release.
Orbit changes visible side proportions; pan translates both objects equally
without changing edge directions. Check the gesture, not just the setting.

1. **Rhino default.** Right drag orbits, Shift + right drag pans, middle
   drag pans. Middle click opens the command palette once; dismiss it. In
   Top, right drag pans. A drag must not also open a menu.
2. **Switch to SketchUp in Options.** Confirm the change. The view, selection
   and object count stay intact. In Perspective and Top, middle drag orbits and Shift + middle drag
   pans. Middle click does not show the Rhino palette. Idle right click
   opens context actions for the clicked unlocked object, preserving an already selected group.
   Blank right-click offers only view actions. Locked foreground geometry blocks the
   pick rather than targeting an object behind it. Right drag neither orbits nor executes a command.
   The wheel still zooms. No browser autoscroll or native menu on the canvas.
3. **Interrupt a drawing gesture.** Start Polyline, pick the first point,
   orbit using middle drag and release. Continue at the second point, press
   Enter. Expect a single segment, no extra vertex. One Undo returns to A;
   Redo restores the segment. Repeat but press Esc before point two: no edit.
4. **Separate preferences from documents.** Reload the same browser origin,
   open A and repeat the middle drag. Expect SketchUp. Save as B; compare
   model geometry, IDs, layers and units with A, ignoring timestamps and
   camera state. No interaction profile should be written into B.
5. **Switch back.** Confirm Rhino and open B. Repeat step 1 without a reload,
   then after reload. In a second clean browser profile open B: expect Rhino.
   Switching presets must never consume an Undo step.

Report each step as pass, fail or not run, with the first failing gesture,
active pane and active command. Distinguish a preference that survives reload
from an already mounted viewport actually changing its mouse bindings.

Navigation references: [McNeel](https://docs.mcneel.com/rhino/6/usersguide/en-us/html/ch-04_navigatingviewports.htm)
and [SketchUp](https://help.sketchup.com/en/sketchup/viewing-model).

UX precedent: [Blender keymap presets](https://docs.blender.org/manual/en/4.4/editors/preferences/keymap.html).

Keyboard follow-up: In SketchUp, click the model canvas and start Line (L), Rectangle
(R) or Circle (C); M/Q/S enter Move, Rotate and Scale picking without default
distances, rotations or factors. Space cancels those ordinary tools without clearing selection or repeating
a command. Blank/idle Space is non-destructive. Text focus, held keys, IME and
modified actions must not start these tools. Click the command line and type P or S: expect literal text, not viewport tools. Clear it and click the model canvas again.
P arms Push/Pull without editing. In a single Perspective pane with clipping off,
pick a visible unlocked face of an ordinary standalone box or a native extrusion
cap. Move to see the verified shell preview; click at the shown point or press
Enter to commit once. Before a preview is rendered, Enter must not edit. Esc,
an invalidated target or a changed document must leave the scene untouched.
This is not general SketchUp face healing, group editing or exact-solid editing.

Straight-segment axis lock: in SketchUp, start Line or Polyline and pick the first
point. Right/Left/Up lock the current pointer pick to world X/Y/Z respectively
through the last vertex. Press the same arrow to unlock. Commit a segment and
check the lock clears; rotate an end-on axis into view before picking it. Numeric
3D coordinates and the document construction plane are not changed by the lock.
This does not test automatic inference or other tools.
