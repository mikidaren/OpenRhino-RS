import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { RhinoTopToolbar, type RhinoTopToolbarProps } from "./RhinoToolbars";

vi.mock("react", async importOriginal => ({
  ...await importOriginal<typeof import("react")>(),
  // The closed display-mode popup has no layout to measure in a static render.
  useLayoutEffect: () => undefined,
}));

function render(activeTab: RhinoTopToolbarProps["activeTab"], exactAuthority: boolean) {
  const onRunCommand = vi.fn();
  const markup = renderToStaticMarkup(<RhinoTopToolbar
    activeTab={activeTab} exactAuthority={exactAuthority}
    onTabChange={() => {}} displayMode="shaded" viewportLayout="single"
    gumballEnabled={false} onRunCommand={onRunCommand} onOpenShortcuts={() => {}}
  />);
  expect(onRunCommand).not.toHaveBeenCalled();
  return markup;
}

describe("exact Rust v2 Rhino ribbon", () => {
  it("shows each exact subobject editor once, and only in the exact Solid ribbon", () => {
    const exactSolid = render("Solid", true);
    expect(exactSolid.match(/aria-label="OffsetFace"/g) ?? []).toHaveLength(1);
    expect(exactSolid.match(/aria-label="MoveEdge"/g) ?? []).toHaveLength(1);
    expect(exactSolid).toContain("selected exact face");
    expect(exactSolid).toContain("selected exact edge");
    for (const other of [render("Solid", false), render("Transform", true)]) {
      expect(other).not.toContain('aria-label="OffsetFace"');
      expect(other).not.toContain('aria-label="MoveEdge"');
    }
    expect(render("Solid", false)).toContain('aria-label="PushPull"');
  });

  it("exposes curve-wall CutOpening only on the exact Solid ribbon", () => {
    expect(render("Solid", true).match(/aria-label="CutOpening"/g) ?? []).toHaveLength(1);
    expect(render("Solid", false)).not.toContain('aria-label="CutOpening"');
  });

  it("keeps the existing exact transform, Line and Split entries discoverable", () => {
    const transform = render("Transform", true);
    for (const command of ["Rotate", "Rotate3D", "Scale", "Scale1D", "Scale2D", "ScaleNU", "Mirror", "Split"]) {
      expect(transform).toContain('aria-label="' + command + '"');
    }
    expect(transform).toContain("selected exact body");
    expect(render("Curve", true)).toContain('aria-label="Line"');
  });
});
