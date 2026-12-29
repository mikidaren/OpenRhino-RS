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
    expect(exactSolid).not.toMatch(/title="(?:OffsetFace|MoveEdge)/);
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

  it("renders Wave 2 modeling and drawing actions only in the matching exact ribbon",()=>{
    for(const [tab,names] of [["Solid",["FilletEdgeChain","VariableFilletEdge","ShellWithOpenings","SplitHeightfieldByPlane","DoorwayDifference"]],
      ["Drafting",["ExportNative3DM","Make2DSVG","Make2DDXF"]]] as const){
      const exact = render(tab,true), ordinary=render(tab,false);
      for(const name of names){
        expect(exact).toContain('aria-label="'+name+'"'); expect(ordinary).not.toContain('aria-label="'+name+'"');
      }
    }
  });
  it("keeps the existing exact transform, Line and Split entries discoverable", () => {
    const transform = render("Transform", true);
    for (const command of ["Rotate", "Rotate3D", "Scale", "Scale1D", "Scale2D", "ScaleNU", "Mirror", "Split"]) {
      expect(transform).toContain('aria-label="' + command + '"');
    }
    expect(render("Curve", true)).toContain('aria-label="Line"');
  });
});

/** The full `<button ...>` opening tag for a ribbon command, matched by aria-label. */
function buttonTag(markup: string, name: string): string {
  const match = markup.match(new RegExp(`<button[^>]*aria-label="${name}"[^>]*>`));
  expect(match).not.toBeNull();
  return match?.[0] ?? "";
}

/** Assert exactly which ribbon commands are enabled vs planned (`aria-disabled="true"`). */
function expectButtonStates(markup: string, enabled: readonly string[], disabled: readonly string[]) {
  const isDisabled = (name: string) => buttonTag(markup, name).includes('aria-disabled="true"');
  expect(enabled.filter(isDisabled)).toEqual([]);
  expect(disabled.filter((name) => !isDisabled(name))).toEqual([]);
}

describe("exact ribbon availability mirrors the left tools", () => {
  it("Surface ribbon enables left-tool and exact-only commands only", () => {
    expectButtonStates(render("Surface", true),
      ["Plane", "Plane3Point", "PlaneVertical", "EdgeSrf", "SrfPt", "PlanarSrf", "Loft", "ExtrudeCrv", "Revolve", "Sweep1", "Sweep2", "Split", "Cap", "FilletEdge", "ChamferEdge", "Shell", "ExtrudeSrf", "OffsetSrf", "Pipe", "SrfPtGrid", "NetworkSrf", "Patch", "FilletSrf", "BlendSrf", "UnrollSrf", "CreateSolid", "MatchSrf", "MergeSrf"],
      ["DevLoft", "FitSrf", "FlattenSrf", "SoftTransformSrf", "BlendEdge", "GlobalEdgeContinuity"]);
  });

  it("Curve ribbon enables left-tool and exact-only commands only", () => {
    expectButtonStates(render("Curve", true),
      ["Line", "Polyline", "InterpCrv", "Curve", "Circle", "Arc", "Ellipse", "Helix", "Spiral", "Rectangle", "Polygon", "Parabola", "Catenary", "Offset", "Fillet", "Chamfer", "Extend", "Divide", "CloseCrv", "FilletCorners", "Rebuild", "ExtrudeCrv", "Revolve", "NurbsCurve", "Offset2D", "Trim2D", "Fillet2D", "Chamfer2D", "JoinCurves", "Loft", "Pipe", "BlendCrv", "DupEdge", "DupBorder", "Project", "Pull"],
      ["Elmo", "InflateCrv", "StretchCrv"]);
  });

  it("Solid ribbon enables left-tool and exact-only commands only", () => {
    expectButtonStates(render("Solid", true),
      ["Box", "Cylinder", "Sphere", "Cone", "Plane", "ExtrudeCrv", "ExtrudeCrvSolid", "Revolve", "PushPull", "FilletEdge", "ChamferEdge", "Shell", "WireCut", "MergeAllCoplanarFaces", "OffsetFace", "MoveEdge", "CutOpening", "OffsetSolid", "BooleanUnion", "BooleanDifference", "BooleanIntersection", "BooleanSplit", "Loft", "Inset", "Ellipsoid", "Torus", "Pyramid", "Tube", "Pipe"],
      []);
  });

  it("SubD ribbon plans every command the left tools cannot run", () => {
    expectButtonStates(render("SubD", true), ["PointsOn","SubDBox","SubDPlane","SubDSphere","SubDCylinder","ToNURBS"], ["SubDTorus","SubDCone"]);
  });
});
