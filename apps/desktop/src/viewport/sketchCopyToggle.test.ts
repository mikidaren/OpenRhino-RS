import { describe, expect, it, vi } from "vitest";
import { canToggleSketchCopy, installSketchCopyToggle } from "./sketchCopyToggle";
import type { InteractionProfile } from "./interactionProfile";

function setup(macOS = false) {
  const winTarget = new EventTarget();
  const docTarget = new EventTarget();
  const doc = Object.assign(docTarget, {
    activeElement: { tagName: "CANVAS" } as unknown as Element,
    querySelector: vi.fn(() => null),
  });
  let profile: InteractionProfile = "sketchup";
  let session: { commandName: string; options: Record<string, string> } | null = {
    commandName: "Move",
    options: {},
  };
  const onToggle = vi.fn();
  const dispose = installSketchCopyToggle({
    profile: () => profile,
    session: () => session,
    onToggle,
    macOS,
    win: winTarget as unknown as Window,
    doc: doc as unknown as Document,
  });
  const key = (type: "keydown" | "keyup", attrs: Record<string, unknown>) => {
    const e = Object.assign(new Event(type, { cancelable: true }), attrs);
    winTarget.dispatchEvent(e);
    return e.defaultPrevented;
  };
  return {
    onToggle,
    doc,
    setProfile: (p: InteractionProfile) => { profile = p; },
    setSession: (s: typeof session) => { session = s; },
    key,
    pointerDown: () => docTarget.dispatchEvent(new Event("pointerdown")),
    blur: () => winTarget.dispatchEvent(new Event("blur")),
    dispose,
  };
}

describe("sketchCopyToggle", () => {
  it("identifies eligible copy-toggle commands", () => {
    for (const commandName of ["Move", "Rotate", "Rotate3D", "Scale", "Scale1D", "Scale2D", "Mirror"]) {
      expect(canToggleSketchCopy({ commandName, options: {} })).toBe(true);
      expect(canToggleSketchCopy({ commandName, options: { __selecting: "Yes" } })).toBe(false);
    }
    expect(canToggleSketchCopy({ commandName: "Line", options: {} })).toBe(false);
    expect(canToggleSketchCopy({ commandName: "Rectangle", options: {} })).toBe(false);
    expect(canToggleSketchCopy(null)).toBe(false);
  });

  it("toggles copy on a clean Control tap (Windows) or Alt tap (macOS) in SketchUp mode", () => {
    const win = setup(false);
    expect(win.key("keydown", { key: "Control" })).toBe(false);
    expect(win.key("keyup", { key: "Control" })).toBe(true);
    expect(win.onToggle).toHaveBeenCalledTimes(1);
    win.dispose();

    const mac = setup(true);
    expect(mac.key("keydown", { key: "Alt" })).toBe(false);
    expect(mac.key("keyup", { key: "Alt" })).toBe(true);
    expect(mac.onToggle).toHaveBeenCalledTimes(1);
    mac.dispose();
  });

  it("does not toggle on chords, Ctrl+Click, blur, Rhino profile, input focus, or open modal", () => {
    const h = setup(false);

    // Ctrl+Z
    h.key("keydown", { key: "Control" });
    h.key("keydown", { key: "z" });
    h.key("keyup", { key: "Control" });
    // Ctrl+Click
    h.key("keydown", { key: "Control" });
    h.pointerDown();
    h.key("keyup", { key: "Control" });
    // Window blur
    h.key("keydown", { key: "Control" });
    h.blur();
    h.key("keyup", { key: "Control" });
    // Ctrl+Shift
    h.key("keydown", { key: "Control", shiftKey: true });
    h.key("keyup", { key: "Control" });
    // Rhino profile
    h.setProfile("rhino");
    h.key("keydown", { key: "Control" });
    h.key("keyup", { key: "Control" });
    // Editable field focused
    h.setProfile("sketchup");
    h.doc.activeElement = { tagName: "INPUT" } as unknown as Element;
    h.key("keydown", { key: "Control" });
    h.key("keyup", { key: "Control" });
    // Modal open
    h.doc.activeElement = { tagName: "CANVAS" } as unknown as Element;
    h.doc.querySelector.mockReturnValue({} as never);
    h.key("keydown", { key: "Control" });
    h.key("keyup", { key: "Control" });

    expect(h.onToggle).not.toHaveBeenCalled();
    h.dispose();
  });
});
