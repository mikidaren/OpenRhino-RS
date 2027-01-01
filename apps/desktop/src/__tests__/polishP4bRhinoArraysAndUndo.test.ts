import { beginCell } from "../rhino/unitCell";
import { WORLD_TOP_CPLANE } from "../viewport/cplane";
import { listenViewportQuality } from "../viewport/useViewportEnvironment";
import { GRAPHICS_QUALITY_STORAGE_KEY, QUALITY_PRESETS, loadGraphicsQuality, saveGraphicsQuality, type GraphicsQualitySettings } from "../viewport/graphicsQuality";
import { useWorkspaceUiScale } from "../viewport/useWorkspaceUiScale";
import { createElement, type CSSProperties } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import {
  applyInteractivePoint,
  applyInteractiveTextInput,
  computeInteractivePreview,
  finishInteractiveSession,
  isInteractiveViewportCommand,
  startInteractiveSession,
  updateInteractiveSelection,
} from "../rhino/interactive";
import type { TriMeshData } from "../types/blueprint";

// @ts-expect-error -- Vite ?raw import
import rawApp from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawLights from "../viewport/lights.ts?raw";
// @ts-expect-error -- Vite ?raw import
import rawDrafting from "../viewport/drafting.ts?raw";
// @ts-expect-error -- Vite ?raw import
import rawMenuBar from "../components/RhinoMenuBar.tsx?raw";

/* ---------------------------------------------------------------- helpers */

type Pt = [number, number, number];
type Session = ReturnType<typeof startInteractiveSession>;
type Outcome = ReturnType<typeof applyInteractivePoint>;

/** Widened action shapes the P-4K flows add on top of SessionStepOutcome. */
type ArrTransform = {
  kind: string;
  arrayCount?: number;
  arrayVector?: Pt;
  arrayCounts?: Pt;
  arraySpacing?: Pt;
  rotateDegZ?: number;
  targetIds?: string[];
  [key: string]: unknown;
};
type CreateAction = {
  kind: string;
  points?: Pt[];
  position?: Pt;
  at?: Pt;
  target?: Pt;
  text?: string;
  [key: string]: unknown;
};

function arrTransform(out: Outcome): ArrTransform | undefined {
  return out.transformAction as unknown as ArrTransform | undefined;
}
function createActionOf(out: Outcome): CreateAction | undefined {
  return (out as Outcome & { createAction?: CreateAction }).createAction;
}
function firstPointOf(action: CreateAction | undefined): Pt | undefined {
  return action?.points?.[0] ?? action?.position ?? action?.at ?? action?.target;
}

function makeMesh(id: string, positions: Pt[] = [[0, 0, 0], [1, 0, 0], [0, 1, 0]]): TriMeshData {
  return {
    id,
    name: id,
    layer: "Default",
    color: [180, 180, 180],
    positions,
    normals: positions.map(() => [0, 0, 1] as Pt),
    indices: [],
    edges: positions.map((p) => [p[0], p[1], p[2]] as Pt),
  };
}

function expectVecClose(actual: readonly number[] | undefined, expected: readonly number[], digits = 6): void {
  expect(actual).toBeDefined();
  expect(actual?.length).toBe(expected.length);
  expected.forEach((value, index) => expect(actual?.[index]).toBeCloseTo(value, digits));
}
function expectPt(actual: Pt | undefined, expected: Pt): void {
  expectVecClose(actual, expected);
}

function expectContinue(out: Outcome): Session {
  expect(out.status).toBe("continue");
  expect(out.session).not.toBeNull();
  return out.session as Session;
}
function expectCommit(out: Outcome): void {
  expect(out.status).toBe("commit");
  expect(out.session).toBeNull();
}

function pick(session: Session, point: Pt, meshes: TriMeshData[] = []): Outcome {
  return applyInteractivePoint(session, point, "Default", meshes);
}
function typeText(session: Session, text: string, cursor: Pt = [0, 0, 0], meshes: TriMeshData[] = []): Outcome {
  return applyInteractiveTextInput(session, text, cursor, "Default", meshes);
}

/* ------------------------- 1. Verb-noun post-selection (options.__selecting) */

describe("Authentic Rhino verb-noun post-selection (options.__selecting)", () => {
  it("enters post-selection when ArrayLinear is started with an empty selection", () => {
    const session = startInteractiveSession("ArrayLinear", {}, []);
    expect(session.options.__selecting).toBe("Yes");
    // The prompt must invite object selection before any point is picked.
    expect(session.prompt.toLowerCase()).toMatch(/select/);
  });

  it("tells the user to select objects with Shift/Ctrl while selecting", () => {
    const session = startInteractiveSession("ArrayLinear", {}, []);
    const hint = session.prompt.toLowerCase();
    // Either Shift or Ctrl (or "add") is advertised as the multi-select modifier.
    expect(hint).toMatch(/shift|ctrl|add/);
  });

  it("keeps the session in selecting mode on Enter with zero targets (no phantom copies)", () => {
    const session = startInteractiveSession("ArrayLinear", {}, []);
    const out = typeText(session, "");
    expect(out.status).toBe("continue");
    expect(out.session).not.toBeNull();
    expect(out.session?.options.__selecting).toBe("Yes");
    expect(out.newMeshes ?? []).toHaveLength(0);
    expect(out.transformAction).toBeUndefined();
  });

  it("updateInteractiveSelection updates selectedTargetIds", () => {
    const session = startInteractiveSession("ArrayLinear", {}, []);
    const updated = updateInteractiveSelection(session, ["m1", "m2"]);
    expect(updated.selectedTargetIds).toEqual(["m1", "m2"]);
  });

  it("updateInteractiveSelection returns a new session without mutating the original", () => {
    const session = startInteractiveSession("ArrayLinear", {}, []);
    const updated = updateInteractiveSelection(session, ["m1", "m2"]);
    expect(updated).not.toBe(session);
    expect(session.selectedTargetIds).toEqual([]);
  });

  it("Enter after targets are selected clears __selecting and advances into Step 0", () => {
    const session = startInteractiveSession("ArrayLinear", {}, []);
    const updated = updateInteractiveSelection(session, ["m1", "m2"]);
    const out = typeText(updated, "");
    expect(out.status).toBe("continue");
    expect(out.session).not.toBeNull();
    expect(out.session?.options.__selecting).toBeUndefined();
    expect(out.session?.stepIndex).toBe(0);
    expect(out.session?.selectedTargetIds).toEqual(["m1", "m2"]);
  });

  it("preselection skips post-selection immediately (no __selecting)", () => {
    const session = startInteractiveSession("ArrayLinear", {}, ["m1"]);
    expect(session.options.__selecting).toBeUndefined();
    expect(session.selectedTargetIds).toEqual(["m1"]);
  });

  it("applies the same post-selection gate to Move, Rotate, Scale1D, ArrayPolar and Array", () => {
    for (const command of ["Move", "Rotate", "Scale1D", "ArrayPolar", "Array"]) {
      const empty = startInteractiveSession(command, {}, []);
      expect(empty.options.__selecting, command).toBe("Yes");
      const preselected = startInteractiveSession(command, {}, ["m1"]);
      expect(preselected.options.__selecting, command).toBeUndefined();
    }
  });
});

/* ------------------------- 2. Two-point vector array flows */

describe("2-point vector ArrayLinear / ArrayPolar / Array interactive flows", () => {
  function arrayLinearReady(): { s1: Session; target: TriMeshData } {
    const target = makeMesh("m1");
    const s0 = startInteractiveSession("ArrayLinear", {}, ["m1"]);
    const typed = expectContinue(typeText(s0, "4", [0, 0, 0], [target]));
    const s1 = expectContinue(pick(typed, [0, 0, 0], [target]));
    return { s1, target };
  }

  it("typing a count at Step 0 updates the Items option", () => {
    const target = makeMesh("m1");
    const s0 = startInteractiveSession("ArrayLinear", {}, ["m1"]);
    const out = typeText(s0, "4", [0, 0, 0], [target]);
    expect(out.status).toBe("continue");
    const itemsKey = Object.keys(out.session?.options ?? {}).find((k) => k.toLowerCase() === "items");
    expect(itemsKey).toBeDefined();
    expect(out.session?.options[itemsKey as string]).toBe("4");
  });

  it("ArrayLinear preview at [10,5,0] emits 3 ghost meshes", () => {
    const { s1, target } = arrayLinearReady();
    const preview = computeInteractivePreview(s1, [10, 5, 0], [target]);
    expect(preview.meshes.length).toBe(3);
  });

  it("ArrayLinear commits array_linear with arrayCount 4 and arrayVector [10,5,0]", () => {
    const { s1, target } = arrayLinearReady();
    const staged = pick(s1, [10, 5, 0], [target]);
    expect(staged.transformAction).toBeUndefined();
    const out = finishInteractiveSession(expectContinue(staged), "Default");
    expectCommit(out);
    const action = arrTransform(out);
    expect(action?.kind).toBe("array_linear");
    expect(action?.arrayCount).toBe(4);
    expectVecClose(action?.arrayVector, [10, 5, 0]);
    expect(action?.targetIds).toEqual(["m1"]);
  });

  it("ArrayPolar previews rotated ghosts and commits array_polar (count 6, 360 degrees)", () => {
    const target = makeMesh("m1");
    const s0 = startInteractiveSession("ArrayPolar", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0], [target]));
    const preview = computeInteractivePreview(s1, [10, 0, 0], [target]);
    expect(preview.meshes.length).toBeGreaterThan(0);
    const out = pick(s1, [10, 0, 0], [target]);
    expectCommit(out);
    const action = arrTransform(out);
    expect(action?.kind).toBe("array_polar");
    expect(action?.arrayCount).toBe(6);
    expect(action?.rotateDegZ).toBeCloseTo(360, 6);
  });

  it("rectangular Array uses count fields and cell spacing, producing copies only on confirmation", () => {
    const target = makeMesh("m1");
    const s0 = beginCell(WORLD_TOP_CPLANE, [target], []).session!;
    const counts = ["3","2","1"].reduce((session,count) =>
      expectContinue(typeText(session,count,[0,0,0],[target])),s0);
    const first = expectContinue(pick(counts,[0,0,0],[target]));
    const second = pick(first,[10,8,0],[target]);
    expect(second.cellEdit).toBeUndefined();
    const out = finishInteractiveSession(expectContinue(second),"Default");
    expectCommit(out);
    expect(out.cellEdit?.offsets).toEqual([[0,8,0],[10,0,0],[10,8,0],[20,0,0],[20,8,0]]);
  });

});

/* ------------------------- 3. Interactive point-picking for annotations/lights */

describe("Interactive viewport point-picking for Dot/Text/Leader/Dim/DimAligned/lights", () => {
  it("registers all 7 annotation/light commands as interactive viewport commands", () => {
    for (const command of ["Dot", "Text", "Leader", "Dim", "DimAligned", "PointLight", "Spotlight"]) {
      expect(isInteractiveViewportCommand(command), command).toBe(true);
    }
  });

  it("retains the free 3D Dot location while awaiting its label before a single commit", () => {
    const s0 = startInteractiveSession("Dot", {}, []);
    const pending = pick(s0, [12, 34, 5]);
    expect(pending.createAction).toBeUndefined();
    const out = typeText(expectContinue(pending), "Survey mark");
    expectCommit(out);
    const action = createActionOf(out);
    expect(action?.kind).toBe("dot");
    expect(action?.points).toEqual([[12, 34, 5]]);
    expect(action?.text).toBe("Survey mark");
  });

  it("Text picks [3,4,0] and commits text at that point", () => {
    const s0 = startInteractiveSession("Text", {}, []);
    const out = pick(s0, [3, 4, 0]);
    expectCommit(out);
    const action = createActionOf(out);
    expect(action?.kind).toBe("text");
    expectPt(firstPointOf(action), [3, 4, 0]);
  });

  it("Dim commits all 3 picked points", () => {
    const s0 = startInteractiveSession("Dim", {}, []);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const s2 = expectContinue(pick(s1, [10, 0, 0]));
    const out = pick(s2, [5, 3, 0]);
    expectCommit(out);
    const action = createActionOf(out);
    expect(action?.kind).toBe("dim");
    expect(action?.points?.length).toBe(3);
    expectPt(action?.points?.[0], [0, 0, 0]);
    expectPt(action?.points?.[1], [10, 0, 0]);
    expectPt(action?.points?.[2], [5, 3, 0]);
  });

  it("DimAligned commits all 3 picked points", () => {
    const s0 = startInteractiveSession("DimAligned", {}, []);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const s2 = expectContinue(pick(s1, [10, 0, 0]));
    const out = pick(s2, [5, 3, 0]);
    expectCommit(out);
    const action = createActionOf(out);
    expect(action?.kind).toBe("dim_aligned");
    expect(action?.points?.length).toBe(3);
    expectPt(action?.points?.[2], [5, 3, 0]);
  });

  it("Leader commits both picked points", () => {
    const s0 = startInteractiveSession("Leader", {}, []);
    const s1 = expectContinue(pick(s0, [1, 2, 0]));
    const out = pick(s1, [5, 6, 0]);
    expectCommit(out);
    const action = createActionOf(out);
    expect(action?.kind).toBe("leader");
    expect(action?.points?.length).toBe(2);
    expectPt(action?.points?.[0], [1, 2, 0]);
    expectPt(action?.points?.[1], [5, 6, 0]);
  });

  it("PointLight picks [5,6,12] and commits a point_light there", () => {
    const s0 = startInteractiveSession("PointLight", {}, []);
    const out = pick(s0, [5, 6, 12]);
    expectCommit(out);
    const action = createActionOf(out);
    expect(action?.kind).toBe("point_light");
    expectPt(firstPointOf(action), [5, 6, 12]);
  });

  it("Spotlight commits light source [0,0,0] then target [10,10,20]", () => {
    const s0 = startInteractiveSession("Spotlight", {}, []);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const out = pick(s1, [10, 10, 20]);
    expectCommit(out);
    const action = createActionOf(out);
    expect(action?.kind).toBe("spotlight");
    expect(action?.points?.length).toBe(2);
    expectPt(action?.points?.[0], [0, 0, 0]);
    expectPt(action?.points?.[1], [10, 10, 20]);
    expectPt(out.createAction?.light?.position, [0, 0, 0]);
    expectPt(out.createAction?.light?.target, [10, 10, 20]);
  });
});

it("uses persisted Rhino chrome scale independently of display DPR", () => {
  const saved = new Map([[GRAPHICS_QUALITY_STORAGE_KEY, JSON.stringify({ uiScale: 0 })]]);
  const display = {
    devicePixelRatio: 1,
    innerWidth: 2200,
    localStorage: {
      getItem: (key: string) => saved.get(key) ?? null,
      setItem: (key: string, value: string) => saved.set(key, value),
    },
  };
  const Chrome = ({ profile }: { profile: "rhino" | "sketchup" }) => {
    const scale = useWorkspaceUiScale(profile);
    return createElement("div", { style: { "--tomo-ui-scale": scale } as CSSProperties });
  };
  const render = (profile: "rhino" | "sketchup") => renderToStaticMarkup(createElement(Chrome, { profile }));

  vi.stubGlobal("window", display);
  try {
    expect(render("rhino")).toBe('<div style="--tomo-ui-scale:1.35"></div>');
    expect(render("sketchup")).toBe('<div style="--tomo-ui-scale:1.2"></div>');
    display.devicePixelRatio = 2;
    expect(render("rhino")).toBe('<div style="--tomo-ui-scale:1.35"></div>');
    expect(render("sketchup")).toBe('<div style="--tomo-ui-scale:1.22"></div>');
    saveGraphicsQuality({ ...loadGraphicsQuality(), uiScale: 1.5 });
    expect(render("rhino")).toBe('<div style="--tomo-ui-scale:1.5"></div>');
  } finally {
    vi.unstubAllGlobals();
  }
});

/* ------------------------- 4. Source wiring guards */

describe("Source wiring (?raw guards)", () => {
  it("App takeSnapshot saves cplane, annotations and sceneLights", () => {
    const start = rawApp.indexOf("const takeSnapshot");
    const end = rawApp.indexOf("const pushHistory", start);
    expect(start).toBeGreaterThan(-1);
    expect(end).toBeGreaterThan(start);
    const region = rawApp.slice(start, end);
    expect(region).toContain("cplane");
    expect(region).toContain("annotations");
    expect(region).toContain("sceneLights");
  });

  it("App applySnapshot restores cplane, annotations and sceneLights", () => {
    const start = rawApp.indexOf("const applySnapshot");
    const end = rawApp.indexOf("const commit", start);
    expect(start).toBeGreaterThan(-1);
    expect(end).toBeGreaterThan(start);
    const region = rawApp.slice(start, end);
    expect(region).toContain("cplane");
    expect(region).toContain("annotations");
    expect(region).toContain("sceneLights");
  });

  it("App wires light/annotation selection and move handlers", () => {
    expect(rawApp).toContain("onSelectLight");
    expect(rawApp).toContain("onSelectAnnotation");
    expect(rawApp).toContain("onMoveLight");
    expect(rawApp).toContain("onMoveAnnotation");
  });

  it("lights.ts tags lightId on gizmos and drafting.ts tags annotationId", () => {
    expect(rawLights).toContain("lightId");
    expect(rawDrafting).toContain("annotationId");
  });

  it("switches the live viewport quality and detaches the preference listener on unmount", () => {
    const target = new EventTarget();
    const applied: GraphicsQualitySettings[] = [];
    const dispose = listenViewportQuality(target, settings => applied.push(settings));
    const change = () => target.dispatchEvent(Object.assign(new Event("tomo:graphics-quality-changed"), { detail: QUALITY_PRESETS.high }));
    change();
    target.dispatchEvent(new Event("storage"));
    expect(applied).toEqual([QUALITY_PRESETS.high, loadGraphicsQuality()]);
    dispose();
    change();
    expect(applied).toHaveLength(2);
  });

  it("RhinoMenuBar shows TOMO3D branding", () => {
    expect(rawMenuBar).toContain("TOMO3D");
  });
});
