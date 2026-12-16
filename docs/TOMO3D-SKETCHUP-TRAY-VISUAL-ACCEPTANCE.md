# SketchUp-mode tray visual acceptance

The user's Windows references show a roughly 550px sidebar and approximately
40px title and section rows. The screenshots were taken at different scales;
these are design targets, not a pixel-perfect comparison. The fixture measures
CSS pixels and checks the actual rendered title, section, and separator:
40px chrome, 2px pale seams, blue-grey section strips, near-white body, and a
fixed title over an independently scrolling body. At 1920px use about 550px
of width, and at 420px constrain the tray to about 223px. Native keyboard focus
must be distinct from hover and must not trigger a modeling command.

Run the visual smoke against a loopback staging build in a fresh context:

```sh
node tools/cad-smoke/sketchup-tray-visual.cjs http://127.0.0.1:1420/
```

It uses Playwright Core and Chromium (`CAD_CHROMIUM` optionally points to a
local browser binary), does not load a drawing, and blocks outbound requests.
Set `CAD_TRAY_VISUAL_PNG=/path/to/tray.png` to save only the tray crop. The
separate functional smoke exercises the real viewport and model commands;
this visual smoke does not duplicate it or claim the screenshot marks a
working material, environment, or shadow function.

## Host pin / peek behavior

This is a host contract, not a second state machine in the tray shell.
SketchUp's [official tray help](https://help.sketchup.com/en/sketchup/dialog-boxes-and-trays)
says pinning a docked tray keeps it visible. TOMO3D's unpinned behavior should
be accepted as follows, by keyboard and pointer, without modeling side effects:

1. Pinned: leave the tray by mouse and keyboard; the tray remains present and
   the viewport owns only the remaining width.
2. Unpin via Space with focus on the pin and move the pointer away. The open
   tray should still be visible while that control or one of its children has
   keyboard focus. The mode must not change by hover alone.
3. Move focus out while the pointer is still in the tray; it should still be
   open. Once both are outside, only the keyboard-accessible rail stays,
   with an honest expanded state and no focusable hidden descendants.
4. Reopen with Enter/Space on the rail and reach the section controls by Tab.
   Pointer-only peek must not steal existing viewport focus. Opening a peek is
   an overlay, not a second viewport resize. When dismissing by keyboard,
   leave focus on a visible owner (normally the rail) and prevent Escape from
   also cancelling a modeling command. Escape inside a local editor belongs
   to that editor first if it consumes the event.
5. Re-pin an open overlay, then leave both pointer and focus: it is docked,
   still visible, and the section and control values are unchanged.
