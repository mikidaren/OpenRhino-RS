import { describe, expect, it, vi } from "vitest";
import { Object3D, PerspectiveCamera, Scene, Vector2, Vector3 } from "three";
import { RhinoGumball } from "../viewport/rhinoGumball";
import {
  INTERACTIVE_VIEWPORT_COMMANDS,
  applyInteractivePoint,
  applyInteractiveTextInput,
  computeInteractivePreview,
  isInteractiveViewportCommand,
  scaleCurveAlongAxis,
  scaleMeshAlongAxis,
  startInteractiveSession,
} from "../rhino/interactive";
import type { SessionStepOutcome } from "../rhino/interactive";
import {
  expandSelectionForGroupsAndBlocks,
  propagateBlockAddition,
  resolveDoubleClickTarget,
  syncBlockSiblingsDelta,
} from "../rhino/groupEdit";
import type { BlockInstanceLike, GroupEditContext, Vec3Tuple } from "../rhino/groupEdit";
import type { CurveData, InteractiveSessionState, TriMeshData } from "../types/blueprint";

// @ts-expect-error -- Vite ?raw import
import rawViewport from "../components/Viewport3D.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawInspector from "../components/ArchInspector.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawApp from "../App.tsx?raw";
// @ts-expect-error -- Vite ?raw import
import rawOptionsModal from "../components/RhinoOptionsModal.tsx?raw";

/* ---------------------------------------------------------------- helpers */

type Pt = [number, number, number];

function makeMesh(id: string, positions: Pt[], edges?: Pt[]): TriMeshData {
  return {
    id,
    name: id,
    layer: "Default",
    color: [180, 180, 180],
    positions,
    normals: positions.map(() => [0, 0, 1] as Pt),
    indices: [],
    edges: edges ?? positions.map((p) => [p[0], p[1], p[2]] as Pt),
  };
}

function boxCorners(size = 10): Pt[] {
  const corners: Pt[] = [];
  for (const x of [0, size]) {
    for (const y of [0, size]) {
      for (const z of [0, size]) corners.push([x, y, z] as Pt);
    }
  }
  return corners;
}

function extent(points: readonly Pt[], axis: 0 | 1 | 2): number {
  const values = points.map((p) => p[axis]);
  return Math.max(...values) - Math.min(...values);
}

function expectVecClose(actual: readonly number[] | undefined, expected: readonly number[], digits = 6): void {
  expect(actual).toBeDefined();
  expect(actual?.length).toBe(expected.length);
  expected.forEach((value, index) => expect(actual?.[index]).toBeCloseTo(value, digits));
}

function expectContinue(out: SessionStepOutcome): InteractiveSessionState {
  expect(out.status).toBe("continue");
  expect(out.session).not.toBeNull();
  return out.session as InteractiveSessionState;
}

function pick(session: InteractiveSessionState, point: Pt, meshes: TriMeshData[] = []): SessionStepOutcome {
  return applyInteractivePoint(session, point, "Default", meshes);
}

function typeText(
  session: InteractiveSessionState,
  text: string,
  cursor: Pt = [0, 0, 0],
  meshes: TriMeshData[] = [],
): SessionStepOutcome {
  return applyInteractiveTextInput(session, text, cursor, "Default", meshes);
}

function optionValue(options: Record<string, string>, key: string): string | undefined {
  const hit = Object.keys(options).find((k) => k.toLowerCase() === key.toLowerCase());
  return hit === undefined ? undefined : options[hit];
}

function idFactory(): (prefix: "mesh" | "crv") => string {
  const counts = { mesh: 0, crv: 0 };
  return (prefix) => `${prefix}-${(counts[prefix] += 1)}`;
}

/* ---------------------------------------------- Scale1D (sc1) 3-point scale */

describe("Scale1D (sc1) — 3-point arbitrary-axis scaling", () => {
  it("registers Scale1D and Scale2D as interactive viewport commands", () => {
    expect(isInteractiveViewportCommand("Scale1D")).toBe(true);
    expect(isInteractiveViewportCommand("Scale2D")).toBe(true);
    expect(isInteractiveViewportCommand("scale1d")).toBe(true);
  });

  it("exposes Scale1D and Scale2D in INTERACTIVE_VIEWPORT_COMMANDS", () => {
    expect(INTERACTIVE_VIEWPORT_COMMANDS.has("Scale1D")).toBe(true);
    expect(INTERACTIVE_VIEWPORT_COMMANDS.has("Scale2D")).toBe(true);
  });

  it("walks the authentic 3-step Rhino prompt sequence", () => {
    const s0 = startInteractiveSession("Scale1D", {}, []);
    expect(s0.prompt).toContain("Base point");
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    expect(s1.prompt).toContain("reference point");
    const s2 = expectContinue(pick(s1, [10, 0, 0]));
    expect(s2.prompt).toContain("Second reference point");
    expect(s2.stepIndex).toBe(2);
  });

  it("scaleMeshAlongAxis doubles X extent of a 10x10x10 box along X only", () => {
    const box = makeMesh("box", boxCorners(10));
    const scaled = scaleMeshAlongAxis(box, [0, 0, 0], [1, 0, 0], 2);
    expect(extent(scaled.positions, 0)).toBeCloseTo(20, 9);
    expect(extent(scaled.positions, 1)).toBeCloseTo(10, 9);
    expect(extent(scaled.positions, 2)).toBeCloseTo(10, 9);
  });

  it("scaleMeshAlongAxis stretches only along a 45-degree diagonal axis", () => {
    const mesh = makeMesh("diag", [[1, 1, 0], [-1, 1, 0], [0, 0, 1]]);
    const scaled = scaleMeshAlongAxis(mesh, [0, 0, 0], [1, 1, 0], 2);
    expectVecClose(scaled.positions[0], [2, 2, 0]);
    expectVecClose(scaled.positions[1], [-1, 1, 0]);
    expectVecClose(scaled.positions[2], [0, 0, 1]);
  });

  it("scaleMeshAlongAxis measures the projection from the pivot", () => {
    const scaled = scaleMeshAlongAxis(makeMesh("m", [[12, 0, 0]]), [10, 0, 0], [1, 0, 0], 3);
    expectVecClose(scaled.positions[0], [16, 0, 0]);
  });

  it("scaleMeshAlongAxis clones without mutating positions or edges", () => {
    const mesh = makeMesh("m", [[1, 0, 0], [2, 0, 0]], [[1, 0, 0], [2, 0, 0]]);
    const before = JSON.stringify(mesh);
    const scaled = scaleMeshAlongAxis(mesh, [0, 0, 0], [1, 0, 0], 3);
    expect(JSON.stringify(mesh)).toBe(before);
    expect(scaled).not.toBe(mesh);
    expectVecClose(scaled.positions[0], [3, 0, 0]);
    expectVecClose(scaled.edges[0], [3, 0, 0]);
  });

  it("scaleMeshAlongAxis falls back to the X axis for a zero-length axis", () => {
    const scaled = scaleMeshAlongAxis(makeMesh("m", [[5, 1, 2]]), [0, 0, 0], [0, 0, 0], 2);
    expectVecClose(scaled.positions[0], [10, 1, 2]);
  });

  it("scaleCurveAlongAxis scales curve points along an arbitrary axis and preserves metadata", () => {
    const curve: CurveData = {
      id: "c1",
      name: "Line",
      layer: "Default",
      points: [{ x: 1, y: 0, z: 0 }, { x: -1, y: 1, z: 0 }, { x: 0, y: 2, z: 0 }],
      closed: false,
      kind: "Line",
    };
    const scaled = scaleCurveAlongAxis(curve, [0, 0, 0], [1, 1, 0], 2);
    expect(scaled).not.toBe(curve);
    expect(scaled.id).toBe("c1");
    expect(scaled.kind).toBe("Line");
    expect(scaled.closed).toBe(false);
    expectVecClose([scaled.points[0].x, scaled.points[0].y, scaled.points[0].z], [1.5, 0.5, 0]);
    expectVecClose([scaled.points[1].x, scaled.points[1].y, scaled.points[1].z], [-1, 1, 0]);
    expectVecClose([scaled.points[2].x, scaled.points[2].y, scaled.points[2].z], [1, 3, 0]);
    expect(curve.points[0]).toEqual({ x: 1, y: 0, z: 0 });
  });

  it("3-point flow commits scale1d with factor 2.5 along X", () => {
    const s0 = startInteractiveSession("Scale1D", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const s2 = expectContinue(pick(s1, [10, 0, 0]));
    const out = pick(s2, [25, 0, 0]);
    expect(out.status).toBe("commit");
    expect(out.session).toBeNull();
    expect(out.transformAction?.kind).toBe("scale1d");
    expect(out.transformAction?.scaleFactor).toBeCloseTo(2.5, 9);
    expectVecClose(out.transformAction?.scaleAxis, [1, 0, 0]);
    expect(out.transformAction?.pivot).toEqual([0, 0, 0]);
    expect(out.transformAction?.targetIds).toEqual(["m1"]);
  });

  it("preview at step 2 shows a ghost mesh and a Scale1D HUD label", () => {
    const target = makeMesh("m1", boxCorners(10));
    const s0 = startInteractiveSession("Scale1D", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0], [target]));
    const s2 = expectContinue(pick(s1, [10, 0, 0], [target]));
    const preview = computeInteractivePreview(s2, [25, 0, 0], [target]);
    expect(preview.meshes.length).toBeGreaterThan(0);
    expect(extent(preview.meshes[0]!.positions, 0)).toBeCloseTo(25, 6);
    expect(extent(preview.meshes[0]!.positions, 1)).toBeCloseTo(10, 6);
    expect(preview.guideLines.length).toBeGreaterThanOrEqual(2);
    expect(preview.dimensionLabel).toContain("Scale1D");
    expect(preview.dimensionLabel).toContain("2.50");
  });

  it("numeric factor waits for the picked direction, including flattening", () => {
    const s0 = startInteractiveSession("Scale1D", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const dir = expectContinue(typeText(s1, "3"));
    const out = pick(dir, [0, 0, 8]);
    expect(pick(expectContinue(typeText(s1, "0")), [0, 2, 0]).transformAction?.scaleFactor).toBe(0);
    expect(out.status).toBe("commit");
    expect(out.transformAction?.kind).toBe("scale1d");
    expect(out.transformAction?.scaleFactor).toBe(3);
    expectVecClose(out.transformAction?.scaleAxis, [0, 0, 1]);
  });

  it("keeps the base fixed, rejecting coincident reference, and projects P2 consistently", () => {
    const s = startInteractiveSession("Scale1D", {}, ["m", "c"]);
    const p: Pt = [4, 6, -3], ref: Pt = [7, 10, -3], dest: Pt = [4.003, 6.004, -3];
    const a = expectContinue(pick(s,p));
    expect(expectContinue(pick(a,p)).pickedPoints).toHaveLength(1);
    const b = expectContinue(pick(a,ref));
    const mesh = makeMesh("m", [p,ref,[3,13,-3]]);
    const curve: CurveData = {id:"c",kind:"Polyline",points:[{x:7,y:10,z:-3}],closed:false};
    const preview = computeInteractivePreview(b,dest,[mesh],[curve]);
    const action = pick(b,dest).transformAction!;
    expect(action.scaleFactor).toBeCloseTo(.001,10);
    expectVecClose(preview.meshes[0]?.positions[1],dest);
    expectVecClose(preview.meshes[0]?.positions[2],[.003,9.004,-3]);
    expect(preview.curves[0]?.points[0]?.x).toBeCloseTo(dest[0],10);
    expect(typeText(b,"25mm").transformAction?.scaleFactor).toBeCloseTo(.005,10);
    expectVecClose(scaleMeshAlongAxis(mesh,p,action.scaleAxis!,action.scaleFactor!).positions[1],dest);
  });

  it("numeric target length at step 2 yields factor = length / reference", () => {
    const s0 = startInteractiveSession("Scale1D", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const s2 = expectContinue(pick(s1, [10, 0, 0]));
    const out = typeText(s2, "15", [0, 5, 0]);
    expect(out.status).toBe("commit");
    expect(out.transformAction?.kind).toBe("scale1d");
    expect(out.transformAction?.scaleFactor).toBeCloseTo(1.5, 9);
  });

  it("Copy=Yes on Scale1D sets transformAction.copy === true", () => {
    const s0 = startInteractiveSession("Scale1D", { Copy: "Yes" }, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const s2 = expectContinue(pick(s1, [10, 0, 0]));
    const out = pick(s2, [20, 0, 0]);
    expect(out.transformAction?.kind).toBe("scale1d");
    expect(out.transformAction?.copy).toBe(true);
    expect(out.transformAction?.scaleFactor).toBeCloseTo(2, 9);
  });

  it("defaults Copy to No and keeps copy falsy on a plain 3-point commit", () => {
    const s0 = startInteractiveSession("Scale1D", {}, ["m1"]);
    expect(optionValue(s0.options, "Copy")).toBe("No");
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const s2 = expectContinue(pick(s1, [10, 0, 0]));
    const out = pick(s2, [20, 0, 0]);
    expect(out.transformAction?.copy).toBeFalsy();
  });
});

/* -------------------------------- Scale2D / Scale / Rotate 3-point flows */

describe("Scale2D / Scale / Rotate 3-point interactive flows", () => {
  it("Scale2D 3-point flow commits scale2d with factor 2", () => {
    const s0 = startInteractiveSession("Scale2D", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const s2 = expectContinue(pick(s1, [10, 0, 0]));
    const out = pick(s2, [20, 0, 0]);
    expect(out.status).toBe("commit");
    expect(out.transformAction?.kind).toBe("scale2d");
    expect(out.transformAction?.scaleFactor).toBeCloseTo(2, 9);
    expect(out.transformAction?.pivot).toEqual([0, 0, 0]);
  });

  it("Scale2D numeric shortcut at step 1 commits the XY factor", () => {
    const s0 = startInteractiveSession("Scale2D", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const out = typeText(s1, "3");
    expect(out.transformAction?.kind).toBe("scale2d");
    expect(out.transformAction?.scaleFactor).toBe(3);
  });

  it("Scale 3-point flow commits scale with factor 1.5", () => {
    const s0 = startInteractiveSession("Scale", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const s2 = expectContinue(pick(s1, [10, 0, 0]));
    const out = pick(s2, [15, 0, 0]);
    expect(out.status).toBe("commit");
    expect(out.transformAction?.kind).toBe("scale");
    expect(out.transformAction?.scaleFactor).toBeCloseTo(1.5, 9);
  });

  it("Scale numeric shortcut at step 1 commits factor 2", () => {
    const s0 = startInteractiveSession("Scale", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const out = typeText(s1, "2");
    expect(out.transformAction?.kind).toBe("scale");
    expect(out.transformAction?.scaleFactor).toBe(2);
  });

  it("Rotate 3-point flow commits rotate with 90 degrees about Z", () => {
    const s0 = startInteractiveSession("Rotate", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const s2 = expectContinue(pick(s1, [10, 0, 0]));
    const out = pick(s2, [0, 10, 0]);
    expect(out.status).toBe("commit");
    expect(out.transformAction?.kind).toBe("rotate");
    expect(out.transformAction?.rotateDegZ).toBeCloseTo(90, 9);
    expect(out.transformAction?.pivot).toEqual([0, 0, 0]);
  });

  it("Rotate numeric shortcut at step 1 commits the typed angle", () => {
    const s0 = startInteractiveSession("Rotate", {}, ["m1"]);
    const s1 = expectContinue(pick(s0, [0, 0, 0]));
    const out = typeText(s1, "45");
    expect(out.transformAction?.kind).toBe("rotate");
    expect(out.transformAction?.rotateDegZ).toBe(45);
  });
});

/* ------------------------------------------ Linked block addition sync */

describe("propagateBlockAddition — linked block addition sync", () => {
  const chairInstances: BlockInstanceLike[] = [
    { instanceId: "iA", blockName: "Chair", memberIds: ["a1"], insertion: [0, 0, 0] },
    { instanceId: "iB", blockName: "Chair", memberIds: ["b1"], insertion: [30, 0, 0] },
    { instanceId: "iC", blockName: "Chair", memberIds: ["c1"], insertion: [0, 40, 0], scale: 2, angleDeg: 90 },
  ];
  const chairBlockCtx: GroupEditContext = {
    kind: "block",
    instanceId: "iA",
    blockName: "Chair",
    memberIds: ["a1"],
  };

  function addedBox(): { id: string; name: string; positions: Vec3Tuple[]; edges: Vec3Tuple[] } {
    return {
      id: "src-box",
      name: "Box",
      positions: [[1, 0, 0], [2, 0, 0]],
      edges: [[1, 0, 0], [2, 0, 0]],
    };
  }

  it("returns an empty result for null or group edit contexts", () => {
    const empty = { addedMeshes: [], addedCurves: [], siblingNewIds: {} };
    expect(propagateBlockAddition([addedBox()], [], chairInstances, null, idFactory())).toEqual(empty);
    expect(
      propagateBlockAddition(
        [addedBox()],
        [],
        chairInstances,
        { kind: "group", name: "G", memberIds: ["a1"] },
        idFactory(),
      ),
    ).toEqual(empty);
  });

  it("returns an empty result when no sibling instance shares the block", () => {
    const solo: BlockInstanceLike[] = [{ instanceId: "iA", blockName: "Chair", memberIds: ["a1"] }];
    expect(propagateBlockAddition([addedBox()], [], solo, chairBlockCtx, idFactory())).toEqual({
      addedMeshes: [],
      addedCurves: [],
      siblingNewIds: {},
    });
  });

  it("clones a new mesh into the translated sibling instance", () => {
    const res = propagateBlockAddition([addedBox()], [], chairInstances, chairBlockCtx, idFactory());
    expect(res.addedMeshes).toHaveLength(2);
    expect(res.addedMeshes[0]!.id).toBe("mesh-1");
    expectVecClose(res.addedMeshes[0]!.positions[0], [31, 0, 0]);
    expectVecClose(res.addedMeshes[0]!.positions[1], [32, 0, 0]);
  });

  it("scales and rotates the addition into a rotated/scaled sibling instance", () => {
    const res = propagateBlockAddition([addedBox()], [], chairInstances, chairBlockCtx, idFactory());
    expectVecClose(res.addedMeshes[1]!.positions[0], [0, 42, 0]);
    expectVecClose(res.addedMeshes[1]!.positions[1], [0, 44, 0]);
    expectVecClose(res.addedMeshes[1]!.edges?.[0], [0, 42, 0]);
  });

  it("maps sibling instance ids to their newly created object ids without touching the edited instance", () => {
    const res = propagateBlockAddition([addedBox()], [], chairInstances, chairBlockCtx, idFactory());
    expect(res.siblingNewIds).toEqual({ iB: ["mesh-1"], iC: ["mesh-2"] });
    expect(res.siblingNewIds).not.toHaveProperty("iA");
  });

  it("does not mutate the added mesh source", () => {
    const source = addedBox();
    propagateBlockAddition([source], [], chairInstances, chairBlockCtx, idFactory());
    expect(source.positions).toEqual([[1, 0, 0], [2, 0, 0]]);
    expect(source.edges).toEqual([[1, 0, 0], [2, 0, 0]]);
  });

  it("propagates added curves with transformed points to every sibling", () => {
    const curve = { id: "src-curve", name: "Line", points: [{ x: 1, y: 0, z: 0 }, { x: 0, y: 1, z: 0 }] };
    const res = propagateBlockAddition([], [curve], chairInstances, chairBlockCtx, idFactory());
    expect(res.addedCurves).toHaveLength(2);
    expect(res.addedCurves[0]!.id).toBe("crv-1");
    expectVecClose([res.addedCurves[0]!.points[0]!.x, res.addedCurves[0]!.points[0]!.y, res.addedCurves[0]!.points[0]!.z], [31, 0, 0]);
    expectVecClose([res.addedCurves[1]!.points[0]!.x, res.addedCurves[1]!.points[0]!.y, res.addedCurves[1]!.points[0]!.z], [0, 42, 0]);
    expectVecClose([res.addedCurves[1]!.points[1]!.x, res.addedCurves[1]!.points[1]!.y, res.addedCurves[1]!.points[1]!.z], [-2, 40, 0]);
  });

  it("maps through the source instance insertion and scale into block-local space", () => {
    const instances: BlockInstanceLike[] = [
      { instanceId: "iA", blockName: "Lamp", memberIds: ["a1"], insertion: [10, 0, 0], scale: 2 },
      { instanceId: "iB", blockName: "Lamp", memberIds: ["b1"], insertion: [30, 0, 0] },
    ];
    const ctx: GroupEditContext = { kind: "block", instanceId: "iA", blockName: "Lamp", memberIds: ["a1"] };
    const res = propagateBlockAddition(
      [{ id: "m", positions: [[11, 0, 0]] as Vec3Tuple[] }],
      [],
      instances,
      ctx,
      idFactory(),
    );
    expectVecClose(res.addedMeshes[0]!.positions[0], [30.5, 0, 0]);
  });

  it("keeps the existing group/block selection and sibling sync helpers working", () => {
    const groups = [{ name: "G1", ids: ["a", "b", "c"] }];
    const instances = [
      { id: "i1", blockName: "Chair", objectIds: ["m1", "m2"] },
      { id: "i2", blockName: "Chair", objectIds: ["m3"] },
    ];
    expect(expandSelectionForGroupsAndBlocks(["b"], groups, instances, null)).toEqual(["b", "a", "c"]);
    expect(resolveDoubleClickTarget("m2", groups, instances, null)).toEqual({
      kind: "block",
      instanceId: "i1",
      blockName: "Chair",
      memberIds: ["m1", "m2"],
    });
    const ctx: GroupEditContext = { kind: "block", instanceId: "i1", blockName: "Chair", memberIds: ["m1", "m2"] };
    const synced = syncBlockSiblingsDelta(
      [{ id: "m2", positions: [[1, 0, 0]] }, { id: "m3", positions: [[1, 0, 0]] }],
      instances,
      ctx,
      { translate: [1, 0, 0] },
    );
    // The edited instance (i1/m2) is NOT transformed; only its sibling (i2/m3) is.
    expect(synced[0]!.positions).toEqual([[1, 0, 0]]);
    expect(synced[1]!.positions).toEqual([[2, 0, 0]]);
  });
});

/* ------------------------------------------------- UI & app wiring checks */

describe("UI & app wiring (?raw source checks)", () => {
  it.each([
    {altKey:false,ctrlKey:false,shiftKey:false,starts:true},
    {altKey:true,ctrlKey:false,shiftKey:false,starts:true},
    {altKey:false,ctrlKey:true,shiftKey:false,starts:true},
    {altKey:false,ctrlKey:true,shiftKey:true,starts:false},
  ])("dispatches the gumball drag modifiers (%j)", ({starts,...keys}) => {
    const camera = new PerspectiveCamera(50,4/3,.1,5000);
    camera.position.z=10;
    camera.updateMatrixWorld(true);
    const target=Object.assign(new EventTarget(),{style:{}}) as unknown as HTMLElement;
    const events=new EventTarget();
    vi.stubGlobal("window",events);
    const onDragStart=vi.fn();
    const handle={kind:"scale" as const,axisIndex:0,axisLocal:new Vector3(1,0,0)};
    const tool=new RhinoGumball({scene:new Scene(),domElement:target,pivot:new Object3D(),
      getCamera:()=>camera,toNdc:(x,y)=>new Vector2(x/400,-y/300),isCopy:()=>false,onDragStart});
    try {
      tool.setEnabled(true);
      tool.update(camera);
      vi.spyOn(tool,"pick").mockReturnValue(handle);
      const pointer={button:0,pointerId:1,clientX:60,clientY:0,metaKey:false,...keys};
      target.dispatchEvent(Object.assign(new Event("pointerdown",{cancelable:true}),pointer));
      if (starts) {
        expect(onDragStart).toHaveBeenCalledTimes(1);
        expect(onDragStart).toHaveBeenCalledWith(handle, keys.altKey || keys.ctrlKey, keys.altKey);
      }
      else expect(onDragStart).not.toHaveBeenCalled();
      events.dispatchEvent(Object.assign(new Event("pointerup",{cancelable:true}),pointer));
    } finally {
      tool.dispose();
      vi.unstubAllGlobals();
    }
  });

  it("Viewport3D tracks altKeyHeldRef for Alt-drag copy", () => {
    expect(rawViewport).toContain("altKeyHeldRef");
    expect(rawViewport).toMatch(/e\.altKey/);
  });

  it("Viewport3D engages copy mode on Alt keydown during a gumball drag", () => {
    expect(rawViewport).toMatch(/altKeyHeldRef\.current\s*=\s*true/);
    expect(rawViewport).toMatch(/setGumballCopy\(true\)/);
  });

  it("ArchInspector renders the Group header card", () => {
    expect(rawInspector).toContain("inspector-group-header");
  });

  it("ArchInspector renders the Block header card", () => {
    expect(rawInspector).toContain("inspector-block-header");
  });

  it("ArchInspector renders the exact v2 selection card without inventing mass properties", () => {
    expect(rawInspector).toContain("exact-v2-selection-card");
    expect(rawInspector).toContain("mass properties will appear once certified by Rust");
  });

  it("App imports and uses the shared arbitrary-axis scale math", () => {
    expect(rawApp).toMatch(/scaleMeshAlongAxis/);
  });

  it("App imports and uses linked block addition propagation", () => {
    expect(rawApp).toMatch(/propagateBlockAddition/);
  });

  it("App passes selectedGroup / selectedBlock to ArchInspector", () => {
    expect(rawApp).toMatch(/selectedGroup\s*=/);
    expect(rawApp).toMatch(/selectedBlock\s*=/);
    expect(rawApp).toContain("exactV2Selection={selectionV2State?.pick ?? null}");
  });

  it("App propagates block additions from the clipboard paste/copy path", () => {
    const start = rawApp.indexOf("copySelectionToClipboard");
    const end = rawApp.indexOf("focusCommandBar", start);
    expect(start).toBeGreaterThan(-1);
    expect(end).toBeGreaterThan(start);
    const slice = rawApp.slice(start, end);
    // Ctrl+C records block links and Ctrl+V appends linked Block instances.
    expect(slice).toContain("clipboardBlockLinksRef");
    expect(slice).toContain("blockInstancesRef.current");
  });

  it("RhinoOptionsModal calls no React hooks after its early return", () => {
    const earlyReturn = rawOptionsModal.indexOf("if (!open) return null;");
    expect(earlyReturn).toBeGreaterThan(-1);
    // Hooks after a conditional return change the hook count between renders
    // and used to crash the Options panel into a black screen.
    expect(rawOptionsModal.slice(earlyReturn)).not.toMatch(/\buse(?:State|Effect|Ref|Memo|Callback)\s*\(/);
  });
});
