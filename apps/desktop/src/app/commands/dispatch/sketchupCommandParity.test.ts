import { afterEach, describe, expect, it, vi } from "vitest";
import { setViewportInteractionProfile } from "../../../rhino/interactionPreference";
import { resolveSketchCommandInput } from "../../../rhino/sketchSuperLine";
import { WORLD_TOP_CPLANE } from "../../../viewport/cplane";
import { createExactLineStartGateV2 } from "../../exactLineAppToolV2";
import { resolveRawCatalogCommand, type ResolveRawCatalogCommandPorts } from "./resolveRawCatalogCommand";
import { runParsedCommandV2, type RunParsedCommandV2Ports } from "./runParsedCommandV2";
import { routeAngle, routeMeasurement } from "./measurement";

const view = {
  documentId: "d",
  revision: 1,
  caches: [{ bodyId: "b1" } as never],
  pointCaches: [],
  curveCaches: [],
  unavailable: [],
  undoDepth: 0,
  redoDepth: 0,
};

function makePorts(locked: boolean, eligibleBlank = false) {
  const log = vi.fn();
  const prompt = vi.fn();
  const issue = vi.fn(async (_parsed: import("../../../rhino/commands").ParsedCommand) => {});
  const body = vi.fn(async () => {});
  const startCurveEdit = vi.fn();
  const startMove = vi.fn();
  const startPushPull = vi.fn(() => true);
  const startSurface = vi.fn();
  const startMeasure = vi.fn();
  const setArraySession = vi.fn();
  const exactV2 = {
    locked: () => locked,
    active: () => (locked ? {} : undefined),
    current: () => (locked ? { documentId: "d", revision: 1 } : undefined),
    ensure: vi.fn(async () => (locked ? {} : undefined)),
  };
  const opts = { units: "m" as const, customAliases: {}, appearance: { language: "en" as const } };
  const raw = {
    rhinoOptionsRef: { current: opts },
    setActivePrompt: prompt,
    setLastCommand: vi.fn(),
    lastExecutedRef: { current: null },
    log,
    exactV2,
    exactEligible: () => eligibleBlank,
    currentExactProjection: () => (locked ? view : undefined),
  } as unknown as ResolveRawCatalogCommandPorts;
  const parsed = {
    documentStore: { getKernelReadProjectionV2: () => (locked ? view : undefined), session: {}, revision: 1 },
    rhinoOptionsRef: { current: opts },
    cplaneRef: { current: WORLD_TOP_CPLANE, version: 0 },
    interactiveSessionRef: { current: null },
    primitiveGate: createExactLineStartGateV2(),
    featurePicker: { cancel: vi.fn() },
    exactCurveEdit: { retireOrdered: vi.fn(), cancel: vi.fn(), start: startCurveEdit },
    exactSurface: { cancel: vi.fn(), start: startSurface },
    solidTool: { cancel: vi.fn(), start: vi.fn() },
    exactMove: {
      accepts: (name: string) => ["Move", "Copy", "Rotate", "Rotate3D", "Scale", "Scale1D", "Scale2D", "Mirror", "Align"].includes(name),
      start: startMove,
      explicit: vi.fn(async () => {}),
    },
    exactPicks: { get: () => ({}), version: 0 },
    exactV2,
    exactEligible: () => eligibleBlank,
    lineLayerReady: () => true,
    setArraySession,
    startExactPushPull: startPushPull,
    exactAngle:{start:startMeasure},
    log,
    executeParsedBody: body,
  } as unknown as RunParsedCommandV2Ports;
  return { raw, parsed, log, prompt, issue, body, startCurveEdit, startMove, startPushPull, startSurface, setArraySession, startMeasure };
}

afterEach(() => setViewportInteractionProfile("rhino"));

describe("SketchUp exact-kernel command parity (Wave 1)", () => {
  it.each(["rhino","sketchup"] as const)("routes bare native Distance in %s through the existing two-point measurement tool",async(profile)=>{
    setViewportInteractionProfile(profile);
    const f=makePorts(true),p=resolveSketchCommandInput("Distance",profile==="sketchup",false,{}, {authority:"exactV2"});
    expect(p?.spec.name).toBe("Distance");
    await resolveRawCatalogCommand(f.raw,"Distance",false,f.issue);
    expect(f.prompt).not.toHaveBeenCalled();expect(f.issue).toHaveBeenCalledOnce();
    await runParsedCommandV2(f.parsed,p!);
    expect(f.startMeasure).toHaveBeenCalledWith("Distance");
    expect(f.body).not.toHaveBeenCalled();
  });
  it.each(["Move", "Copy", "Rotate", "Scale", "Scale1D", "Scale2D", "Mirror", "Align"])(
    "routes %s to exactMove in SketchUp on a locked exact V2 document",
    async (cmd) => {
      setViewportInteractionProfile("sketchup");
      const f = makePorts(true);
      const p = resolveSketchCommandInput(cmd, true, false, {}, { authority: "exactV2" });
      expect(p?.spec.name).toBe(cmd);
      await runParsedCommandV2(f.parsed, p!);
      expect(f.startMove).toHaveBeenCalledOnce();
      expect(f.body).not.toHaveBeenCalled();
    },
  );

  it.each([
    "BooleanUnion",
    "BooleanDifference",
    "BooleanIntersection",
    "BooleanSplit",
    "Offset",
    "Join",
    "Explode",
    "Split",
    "Trim",
    "Extend",
    "Fillet",
    "Chamfer",
    "FilletEdge",
    "ChamferEdge",
    "Shell",
    "OffsetSolid",
    "Cap",
  ])("routes %s to exactCurveEdit in SketchUp on a locked exact V2 document", async (cmd) => {
    setViewportInteractionProfile("sketchup");
    const f = makePorts(true);
    const p = resolveSketchCommandInput(cmd, true, false, {}, { authority: "exactV2" });
    expect(p?.spec.name).toBe(cmd);
    await runParsedCommandV2(f.parsed, p!);
    expect(f.startCurveEdit).toHaveBeenCalledOnce();
    expect(f.body).not.toHaveBeenCalled();
  });

  it("routes Sweep1 to exactSurface in SketchUp on a locked exact V2 document", async () => {
    setViewportInteractionProfile("sketchup");
    const f = makePorts(true);
    const p = resolveSketchCommandInput("Sweep1", true, false, {}, { authority: "exactV2" });
    expect(p?.spec.name).toBe("Sweep1");
    await runParsedCommandV2(f.parsed, p!);
    expect(f.startSurface).toHaveBeenCalledOnce();
    expect(f.body).not.toHaveBeenCalled();
  });

  it("routes PushPull to the native face picker in SketchUp on an active exact V2 document", async () => {
    setViewportInteractionProfile("sketchup");
    const f = makePorts(true);
    const p = resolveSketchCommandInput("PushPull", true, false, {}, { authority: "exactV2" });
    await runParsedCommandV2(f.parsed, p!);
    expect(f.startPushPull).toHaveBeenCalledOnce();
    expect(f.body).not.toHaveBeenCalled();
  });

  it.each(["Rectangle", "Circle", "Arc", "ArcCenter", "Polygon", "Polyline"])(
    "routes %s directly to interactive exact picking in SketchUp when locked (no prompt stall)",
    async (cmd) => {
      setViewportInteractionProfile("sketchup");
      const f = makePorts(true);
      await resolveRawCatalogCommand(f.raw, cmd, false, f.issue);
      expect(f.prompt).not.toHaveBeenCalled();
      expect(f.issue).toHaveBeenCalledOnce();
      const p = resolveSketchCommandInput(cmd, true, false, {}, { authority: "exactV2" });
      await runParsedCommandV2(f.parsed, p!);
      expect(f.setArraySession).toHaveBeenCalled();
      expect(f.body).not.toHaveBeenCalled();
    },
  );

  it.each(["Rectangle", "Circle"])(
    "keeps ordinary fillable-face %s on a blank unlocked SketchUp canvas",
    async (cmd) => {
      setViewportInteractionProfile("sketchup");
      const f = makePorts(false, true);
      const p = resolveSketchCommandInput(cmd, true, false, {});
      await runParsedCommandV2(f.parsed, p!);
      expect(f.setArraySession).not.toHaveBeenCalled();
      expect(f.body).toHaveBeenCalledOnce();
    },
  );

  it("allows Angle and Length measurements in SketchUp profile", () => {
    setViewportInteractionProfile("sketchup");
    const begin = vi.fn();
    const log = vi.fn();
    const opts = { units: "m" as const, appearance: { language: "en" as const } } as never;
    const angleParsed = resolveSketchCommandInput("Angle", true, false, {})!;
    routeAngle({ rhinoOptionsRef: { current: opts }, log, beginInteractiveSession: begin }, { parsed: angleParsed, name: "Angle" });
    expect(begin).toHaveBeenCalledWith("Angle", {}, []);

    const lenParsed = resolveSketchCommandInput("Length", true, false, {})!;
    const lineCurve = { id: "c1", name: "L1", kind: "Line" as const, closed: false, points: [{ x: 0, y: 0, z: 0 }, { x: 3, y: 4, z: 0 }] };
    routeMeasurement(
      {
        physicalEdgeRef: { current: [] },
        nativeSubDSelectionRef: { current: [] },
        groupEditCtxRef: { current: null },
        rhinoOptionsRef: { current: opts },
        selectedMeshIdsRef: { current: [] },
        selectedCurveIdsRef: { current: ["c1"] },
        subObjectRef: { current: null },
        selectedClippingSectionIdRef: { current: null },
        selectedLightIdRef: { current: null },
        selectedAnnotationIdRef: { current: null },
        log,
        refuseRectangleLegacyEdit: () => false,
        resolveSelectedCurves: () => [lineCurve],
      },
      { parsed: lenParsed, name: "Length" },
    );
    expect(log).toHaveBeenCalledWith("result", expect.stringContaining("5"));
  });

  it("allows ShowSelected and UnlockSelected in SketchUp mode", async () => {
    setViewportInteractionProfile("sketchup");
    for (const cmd of ["ShowSelected", "UnlockSelected"]) {
      const f = makePorts(false, true);
      const startProtectedSelection = vi.fn();
      const p = resolveSketchCommandInput(cmd, true, false, {})!;
      await runParsedCommandV2({ ...f.parsed, startProtectedSelection }, p);
      expect(startProtectedSelection).toHaveBeenCalledWith(cmd);
    }
  });
});

it.each(["SubDPlane","SubDBox","SubDSphere","SubDCylinder"])("uses native catalog and no legacy option dialog for fresh SketchUp %s",async name=>{
  setViewportInteractionProfile("sketchup");
  const f=makePorts(false,true);
  await resolveRawCatalogCommand(f.raw,name,false,f.issue);
  expect(f.prompt).not.toHaveBeenCalled();
  expect(f.issue).toHaveBeenCalledOnce();
  expect(f.issue.mock.lastCall?.[0]).toMatchObject({spec:{name}});
  const expected=resolveSketchCommandInput(name,true,false,{}, {authority:"exactV2"})!;
  expect(f.issue.mock.lastCall?.[0].spec).toEqual(expected.spec);
  expect(expected.spec.summary).toMatch(/native (?:SubD|subdivision)/i);
});
