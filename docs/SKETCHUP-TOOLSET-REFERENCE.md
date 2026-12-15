# SketchUp-style workbench tool palette

The column order comes from the [SketchUp 2025 Windows Quick Reference
Card](https://download.sketchup.com/QRC2025/HC-QRC2025-en-SU-Windows.pdf).
[SketchUp's toolbar reference](https://help.sketchup.com/en/sketchup/toolbars)
distinguishes the native Large Tool Set from a separate Solid Tools toolbar
and installed extensions. The displayed icons are original generic symbols.

- The two main columns keep the same tool slots. Active tools have a red
  indicator. The current TOMO3D operations are dispatched without invented
  tool modes. Paint Bucket opens Materials when wired by the host (or the
  old Properties panel); it does not paint individual faces.
- The Orbit slot instead opens real fixed camera presets. The Zoom slot
  fits the selection; free zoom still uses the wheel. The Axes slot offers
  World Top, Front and Right work planes, not interactive axis placement. The
  Protractor slot prompts for an angular dimension; it does not draw guides.
- SketchUp's [Solid Tools reference](https://help.sketchup.com/en/sketchup/modeling-complex-3d-shapes-solid-tools)
  distinguishes union, intersection, outer shell, subtraction, trim, and
  split. Only verified TOMO3D Union and Intersect are enabled in this group.
  Subtract is deliberately unavailable here because its existing operand
  assignment is scene order, unlike SketchUp's cutter-first selection.
- [PiziKu](https://piziku.com/s/install) provides a separate SketchUp plugin
  installer and [catalog](https://piziku.com/s/search). The extension/model
  catalog slots in the narrow rail are reference-only: this toolbar neither
  installs nor invokes outside software. The two other dark top icons, the
  AR mark and the three lower graphics are **not identified**. They expose no
  commands and are not called environment or augmented-reality controls.
