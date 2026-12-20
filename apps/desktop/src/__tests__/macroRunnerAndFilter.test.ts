import { dispatchCommandLine, type CommandLinePorts } from "../app/commands/useCommandDispatch";
import { createElement } from "react";
// @ts-expect-error -- Vite ?raw imports have no TS types here (no vite/client types in tsconfig); Vitest resolves the raw App.tsx source.
import rawAppSource from "../App.tsx?raw";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import {
  DEFAULT_SELECTION_FILTER,
  type SelectionFilterState,
} from "../components/SelectionFilterBar";
import RhinoStatusBar, { type RhinoStatusBarProps } from "../components/RhinoStatusBar";
import { DEFAULT_AIDS } from "../app/constants";
import {
  applySelectionFilterCommand,
  isSelectionFilterCommand,
  parseRhinoMacro,
  selectionFilterCommandKind,
} from "../rhino/macroRunner";

/* ------------------------------------------------------------------ */
/* parseRhinoMacro                                                     */
/* ------------------------------------------------------------------ */

describe("parseRhinoMacro", () => {
  it("returns [] for empty input", () => {
    expect(parseRhinoMacro("")).toEqual([]);
  });

  it("returns [] for whitespace/newline-only input", () => {
    expect(parseRhinoMacro("  \n\t \r\n  ")).toEqual([]);
  });

  it("keeps a single command untouched", () => {
    expect(parseRhinoMacro("Box Width=10 Height=20")).toEqual(["Box Width=10 Height=20"]);
  });

  it("splits semicolon-separated commands", () => {
    expect(parseRhinoMacro("Box;Sphere;Plane")).toEqual(["Box", "Sphere", "Plane"]);
  });

  it("splits multi-line macros on newlines", () => {
    expect(parseRhinoMacro("Box\nSphere Radius=5\nPlane")).toEqual([
      "Box",
      "Sphere Radius=5",
      "Plane",
    ]);
  });

  it("treats CRLF as a single separator", () => {
    expect(parseRhinoMacro("Box\r\nSphere\r\n\r\nPlane")).toEqual(["Box", "Sphere", "Plane"]);
  });

  it("handles mixed separators and drops empty segments", () => {
    expect(parseRhinoMacro(";; Box ;\n\n Sphere;;\n")).toEqual(["Box", "Sphere"]);
  });

  it("strips a leading underscore (English command) prefix", () => {
    expect(parseRhinoMacro("_Box Width=10")).toEqual(["Box Width=10"]);
  });

  it("strips a leading bang prefix", () => {
    expect(parseRhinoMacro("!Sphere Radius=5")).toEqual(["Sphere Radius=5"]);
  });

  it("strips combined !_ and _! prefixes", () => {
    expect(parseRhinoMacro("!_Box;_!Sphere")).toEqual(["Box", "Sphere"]);
  });

  it("strips prefixes per segment and keeps command case and arguments", () => {
    expect(parseRhinoMacro("_box width=10; !SPHERE Radius=5")).toEqual([
      "box width=10",
      "SPHERE Radius=5",
    ]);
  });

  it("drops full-line # comments", () => {
    expect(parseRhinoMacro("# create a box\nBox\n# done")).toEqual(["Box"]);
  });

  it("drops trailing # comments but keeps the command before them", () => {
    expect(parseRhinoMacro("Box Width=10 # a box\nSphere # a sphere")).toEqual([
      "Box Width=10",
      "Sphere",
    ]);
  });

  it("drops full-line and trailing // comments", () => {
    expect(parseRhinoMacro("// header\nBox // make it\nSphere")).toEqual(["Box", "Sphere"]);
  });

  it("returns [] for comment-only input", () => {
    expect(parseRhinoMacro("# only a comment\n// and another\n")).toEqual([]);
  });

  it("does not split on semicolons inside double quotes", () => {
    expect(parseRhinoMacro('Text "one;two;three"; Box')).toEqual(['Text "one;two;three"', "Box"]);
  });

  it("keeps quoted arguments containing spaces in one piece", () => {
    expect(parseRhinoMacro('SaveAs "C:\\my models\\tower 1.3dm"; Box')).toEqual([
      'SaveAs "C:\\my models\\tower 1.3dm"',
      "Box",
    ]);
  });

  it("does not treat # or // inside double quotes as comments", () => {
    expect(parseRhinoMacro('Text "a # b // c"; Box')).toEqual(['Text "a # b // c"', "Box"]);
  });

  it("supports single-quoted arguments", () => {
    expect(parseRhinoMacro("Text 'hello world'; Box")).toEqual(["Text 'hello world'", "Box"]);
  });

  it("does not split or end a quote on an escaped quote", () => {
    expect(parseRhinoMacro('Text "say \\"hi;there\\""; Box')).toEqual([
      'Text "say \\"hi;there\\""',
      "Box",
    ]);
  });

  it("flushes an unterminated quote at end of input instead of dropping it", () => {
    expect(parseRhinoMacro('Text "abc')).toEqual(['Text "abc']);
  });

  it("trims segment edges while preserving inner spacing", () => {
    expect(parseRhinoMacro("   Box   Width=10  ")).toEqual(["Box   Width=10"]);
  });

  it("parses a realistic multi-line Rhino macro end to end", () => {
    const macro = [
      "_Box Width=20 Depth=20 Height=35",
      "!Sphere Radius=5; # decorations",
      "// move everything up",
      "_Move 0,0,10",
    ].join("\n");
    expect(parseRhinoMacro(macro)).toEqual([
      "Box Width=20 Depth=20 Height=35",
      "Sphere Radius=5",
      "Move 0,0,10",
    ]);
  });
});

/* ------------------------------------------------------------------ */
/* SelectionFilter command transitions                                 */
/* ------------------------------------------------------------------ */

function filter(patch: Partial<SelectionFilterState> = {}): SelectionFilterState {
  return { ...DEFAULT_SELECTION_FILTER, ...patch };
}

describe("SelectionFilter command transitions", () => {
  it("bare SelectionFilter opens a closed dock", () => {
    const result = applySelectionFilterCommand(filter(), "SelectionFilter", false);
    expect(result?.open).toBe(true);
    expect(result?.kind).toBe("toggle");
    expect(result?.message).toContain("opened");
  });

  it("bare SelectionFilter closes an open dock (toggle, not force-on)", () => {
    const result = applySelectionFilterCommand(filter(), "SelectionFilter", true);
    expect(result?.open).toBe(false);
    expect(result?.message).toContain("closed");
  });

  it("bare SelectionFilter leaves the filter itself unchanged", () => {
    const current = filter({ curves: false, enabled: false });
    const result = applySelectionFilterCommand(current, "SelectionFilter", false);
    expect(result?.filter).toEqual(current);
    expect(result?.pointsOn).toBeNull();
  });

  it("SelectionFilter Off disables the master switch and shows the dock", () => {
    const result = applySelectionFilterCommand(filter(), "SelectionFilter", false, "Off");
    expect(result?.filter.enabled).toBe(false);
    expect(result?.open).toBe(true);
    expect(result?.message).toContain("OFF");
  });

  it("SelectionFilter On enables the master switch and shows the dock", () => {
    const result = applySelectionFilterCommand(filter({ enabled: false }), "SelectionFilter", false, "On");
    expect(result?.filter.enabled).toBe(true);
    expect(result?.open).toBe(true);
    expect(result?.message).toContain("ON");
  });

  it("Enabled=false parses as OFF (the word 'enabled' is not an ON token here)", () => {
    const result = applySelectionFilterCommand(filter(), "SelectionFilter", false, "Enabled=false");
    expect(result?.filter.enabled).toBe(false);
  });

  it("Enabled=true parses as ON", () => {
    const result = applySelectionFilterCommand(filter({ enabled: false }), "SelectionFilter", false, "Enabled=true");
    expect(result?.filter.enabled).toBe(true);
  });

  it("SelectionFilter Curves Off disables only the curves category", () => {
    const result = applySelectionFilterCommand(filter(), "SelectionFilter", false, "Curves Off");
    expect(result?.filter.curves).toBe(false);
    expect(result?.filter.surfaces).toBe(true);
    expect(result?.filter.meshes).toBe(true);
    expect(result?.open).toBe(true);
  });

  it("recognises the SelectionFilterBar alias as the dock toggle", () => {
    expect(selectionFilterCommandKind("SelectionFilterBar")).toBe("toggle");
    expect(isSelectionFilterCommand("selectionfilterbar")).toBe(true);
  });

  it("recognises !/_ prefixed and lower-case command names", () => {
    expect(selectionFilterCommandKind("!_SelectionFilterEdges")).toBe("Edges");
    expect(selectionFilterCommandKind("_selectionfilternone")).toBe("None");
    expect(isSelectionFilterCommand("SELECTIONFILTERVERTICES")).toBe(true);
  });

  it("SelectionFilterEdges enables sub-object picking, shows the dock and turns grips on", () => {
    const result = applySelectionFilterCommand(filter({ subObjects: false }), "SelectionFilterEdges", false);
    expect(result?.filter.subObjects).toBe(true);
    expect(result?.filter.enabled).toBe(true);
    expect(result?.open).toBe(true);
    expect(result?.pointsOn).toBe(true);
    expect(result?.message).toContain("EDGES");
  });

  it("SelectionFilterFaces enables sub-object picking and shows the dock", () => {
    const result = applySelectionFilterCommand(filter({ subObjects: false }), "SelectionFilterFaces", false);
    expect(result?.filter).toEqual(filter());
    expect(result?.open).toBe(true);
    expect(result?.pointsOn).toBe(true);
  });

  it("SelectionFilterVertices enables sub-object picking and turns grips on", () => {
    const result = applySelectionFilterCommand(filter({ subObjects: false }), "SelectionFilterVertices", false);
    expect(result?.filter.subObjects).toBe(true);
    expect(result?.open).toBe(true);
    expect(result?.pointsOn).toBe(true);
    expect(result?.message).toContain("VERTICES");
  });

  it("SelectionFilterNone clears sub-object picking, turns grips off and still shows the dock", () => {
    const result = applySelectionFilterCommand(filter(), "SelectionFilterNone", false);
    expect(result?.filter.subObjects).toBe(false);
    expect(result?.filter.enabled).toBe(true);
    expect(result?.open).toBe(true);
    expect(result?.pointsOn).toBe(false);
  });

  it("returns null for unrelated commands", () => {
    expect(applySelectionFilterCommand(filter(), "Box", false)).toBeNull();
    expect(applySelectionFilterCommand(filter(), "SelAll", false)).toBeNull();
    expect(isSelectionFilterCommand("ZoomExtents")).toBe(false);
  });

  it("never mutates the current filter", () => {
    const current = filter();
    const snapshot = { ...current };
    const result = applySelectionFilterCommand(current, "SelectionFilterEdges", false);
    expect(current).toEqual(snapshot);
    expect(result?.filter).not.toBe(current);
  });

  it("drives a macro of filter commands through live state, in order", () => {
    const segments = parseRhinoMacro("_SelectionFilterEdges; !SelectionFilter");
    expect(segments).toEqual(["SelectionFilterEdges", "SelectionFilter"]);
    let current = filter({ subObjects: false });
    let open = false;
    for (const segment of segments) {
      const result = applySelectionFilterCommand(current, segment, open);
      expect(result, segment).not.toBeNull();
      if (!result) throw new Error(`expected ${segment} to be a SelectionFilter command`);
      current = result.filter;
      open = result.open;
    }
    // Edges opened the dock and enabled sub-objects; the bare toggle closed it.
    expect(current.subObjects).toBe(true);
    expect(open).toBe(false);
  });
});

/* ------------------------------------------------------------------ */
/* RhinoStatusBar Filter chip                                          */
/* ------------------------------------------------------------------ */

function statusBarProps(patch: Partial<RhinoStatusBarProps> = {}): RhinoStatusBarProps {
  return {
    cursorPos: [0, 0, 0],
    activeLayer: "Default",
    aids: DEFAULT_AIDS,
    selectedCount: 0,
    totalObjects: 3,
    lastCommand: null,
    isTauri: false,
    onToggleAid: () => undefined,
    onGumballModeChange: () => undefined,
    onRunCommand: () => undefined,
    language: "en",
    ...patch,
  };
}

function filterButtonTag(html: string): string {
  const match = /<button[^>]*data-testid="status-selection-filter"[^>]*>/.exec(html);
  expect(match, "Filter button tag").not.toBeNull();
  return match?.[0] ?? "";
}

describe("RhinoStatusBar Filter chip", () => {
  it("renders a Filter button between its neighbouring aid toggles", () => {
    const html = renderToStaticMarkup(createElement(RhinoStatusBar, statusBarProps()));
    expect(html).toContain("Filter");
    expect(html).toContain("SmartTrack");
    expect(html).toContain("Gumball");
    expect(html).toContain("Record History");
    const smartTrack = html.indexOf("SmartTrack");
    const filterIdx = html.indexOf('data-testid="status-selection-filter"');
    const recordHistory = html.indexOf("Record History");
    expect(smartTrack).toBeGreaterThanOrEqual(0);
    expect(filterIdx).toBeGreaterThan(smartTrack);
    expect(filterIdx).toBeLessThan(recordHistory);
  });

  it("marks the chip active while the selection filter is on", () => {
    const html = renderToStaticMarkup(
      createElement(RhinoStatusBar, statusBarProps({ selectionFilterActive: true })),
    );
    const tag = filterButtonTag(html);
    expect(tag).toContain("is-active");
    expect(tag).toContain('aria-pressed="true"');
  });

  it("leaves the chip inactive while the selection filter is off", () => {
    const html = renderToStaticMarkup(
      createElement(RhinoStatusBar, statusBarProps({ selectionFilterActive: false })),
    );
    const tag = filterButtonTag(html);
    expect(tag).not.toContain("is-active");
    expect(tag).toContain('aria-pressed="false"');
  });

  it("exposes the dock open state on the chip", () => {
    const html = renderToStaticMarkup(
      createElement(
        RhinoStatusBar,
        statusBarProps({ selectionFilterActive: true, selectionFilterOpen: true }),
      ),
    );
    expect(filterButtonTag(html)).toContain('data-selection-filter-open="true"');
  });

  it("still renders the chip (inactive, closed) when the new props are omitted", () => {
    const html = renderToStaticMarkup(createElement(RhinoStatusBar, statusBarProps()));
    const tag = filterButtonTag(html);
    expect(tag).toContain('aria-pressed="false"');
    expect(tag).toContain('data-selection-filter-open="false"');
  });
});

/* ------------------------------------------------------------------ */
/* App wiring (source-level regression guards)                         */
/* ------------------------------------------------------------------ */

describe("App wiring", () => {
  const appSource: string = rawAppSource;

  it("handles SelectionFilter commands before the first lazy gap-fill delegation", () => {
    const handlerIdx = appSource.indexOf("applySelectionFilterCommand(");
    const lazyIdx = appSource.indexOf("await executeGapFillR6Command(");
    expect(handlerIdx).toBeGreaterThanOrEqual(0);
    expect(lazyIdx).toBeGreaterThanOrEqual(0);
    expect(handlerIdx).toBeLessThan(lazyIdx);
  });

  it("routes parsed macros and standalone commands with distinct execution modes and the same session fence", async () => {
    let current=true;
    const owns=()=>current;
    const seen: Array<[string, boolean, boolean]> = [];
    const ports: CommandLinePorts = {
      resetLine() {}, finishEmpty: async()=>false, settings:()=>({aliases:{},zh:false,contourActive:false}),
      refuseSave:()=>false, newDocument:async()=>{}, resetPrimitive() {}, beginLine:()=>({stopped:false}),
      batch:async()=>{}, cancelPreviewTools() {}, repeat() {}, log() {},
      issue:async (text, macro, owner) => { seen.push([text,macro,owner===owns]); if(macro)current=false; },
    };
    await dispatchCommandLine(ports,"_Undo; _Redo",false,owns);
    expect(seen).toEqual([["Undo",true,true]]);
    current=true;
    await dispatchCommandLine(ports,"_Redo",false,owns);
    expect(seen).toEqual([["Undo",true,true],["Redo",false,true]]);
  });

  it("passes the Filter chip props to RhinoStatusBar", () => {
    expect(appSource).toContain("onToggleSelectionFilter=");
    expect(appSource).toContain("selectionFilterActive={selectionFilter.enabled}");
    expect(appSource).toContain("selectionFilterOpen={selectionFilterOpen}");
  });

  it("renders the floating SelectionFilterBar dock from selectionFilterOpen state", () => {
    expect(appSource).toContain("{selectionFilterOpen && (");
    expect(appSource).toContain("<SelectionFilterBar");
  });
});

describe("RhinoStatusBar document unit display", () => {
  it("converts the same metre coordinate and grid step to the chosen doc unit", () => {
    const p = statusBarProps({
      cursorPos: [3.9, -0.002, 0],
      aids: { ...DEFAULT_AIDS, gridSnap: true, gridSnapStep: 0.3 },
    });
    const mm = renderToStaticMarkup(createElement(RhinoStatusBar, { ...p, units: "mm" }));
    const metres = renderToStaticMarkup(createElement(RhinoStatusBar, { ...p, units: "m" }));
    expect(mm).toContain("3900.00 mm");
    expect(mm).toContain("-2.00 mm");
    expect(mm).toContain("300 mm");
    expect(metres).toContain("3.90 m");
    expect(metres).toContain("0.3 m");
    expect(metres).toContain('title="Model units: m">m</span>');
    expect(p.cursorPos).toEqual([3.9, -0.002, 0]);
  });
});
