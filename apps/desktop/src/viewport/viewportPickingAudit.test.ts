import { describe, expect, it, vi } from "vitest";
import * as THREE from "three";
import {
  planContextTarget,
  contextTargetCommands,
  type ContextSelection,
} from "./contextTarget";
import { buildControlPointOverlay, makeThreeClippingPlane, buildClippingPlaneGizmo } from "./controlPoints";
import { orthoCurvePickRadius } from "./curvePickRadius";
import { registerCurvePickIndex, indexedCurveCandidates, invalidateCurvePickBounds } from "./curvePickSpatialIndex";
import { installDirectAltCopy } from "./directAltCopy";
import type { PointerFlowHost } from "./viewportPointerPorts";
import { viewportInteractionGeneration } from "../rhino/interactionPreference";

describe("viewport picking audit", () => {
  it("contextTarget rejects null/invalid inputs and stale ids", () => {
    const sel: ContextSelection = { meshIds: ["a"], curveIds: ["b"] };
    expect(planContextTarget(null as any, sel).kind).toBe("blocked");
    expect(planContextTarget({ kind: "picked", type: "mesh", id: "a", owner: { meshIds: ["a"], curveIds: [] } } as any, null as any).kind).toBe("blocked");
    expect(contextTargetCommands(null as any, sel)).toEqual([]);
    const plan = planContextTarget({ kind: "picked", type: "mesh", id: "a", owner: { meshIds: ["a"], curveIds: [] } }, sel);
    expect(contextTargetCommands(plan, { meshIds: ["x"], curveIds: [] })).toEqual([]);
  });

  it("controlPoints handles empty arrays and NaN positions", () => {
    const { group, handles } = buildControlPointOverlay([], new Set(), {}, new Set());
    expect(group).toBeInstanceOf(THREE.Group);
    expect(handles).toEqual([]);
    const curves = [{ id: "c", points: [[NaN, 0, 0], [1, 2, 3]] } as any];
    const res = buildControlPointOverlay(curves, new Set(["c"]), {}, new Set());
    expect(res.handles.length).toBe(1);
    const plane = makeThreeClippingPlane(null as any);
    expect(Number.isFinite(plane.constant)).toBe(true);
    const gizmo = buildClippingPlaneGizmo(undefined as any, NaN);
    expect(gizmo).toBeInstanceOf(THREE.Group);
  });

  it("curvePickRadius guards invalid camera/zoom/pane", () => {
    expect(orthoCurvePickRadius(null as any, 100)).toBe(0);
    expect(orthoCurvePickRadius({ top: 10, bottom: -10, zoom: 0 } as any, 100)).toBe(0);
    expect(orthoCurvePickRadius({ top: 10, bottom: -10, zoom: 1 } as any, 400)).toBeCloseTo(0.25, 5);
    const r = orthoCurvePickRadius({ top: 5, bottom: 5, zoom: 1 } as any, 100);
    expect(r).toBe(0);
  });

  it("curvePickSpatialIndex handles small arrays and invalid ray", () => {
    const curves: any[] = Array.from({ length: 10 }, (_, i) => new THREE.Line(new THREE.BufferGeometry()));
    // less than MIN_CURVES -> returns original
    const ray = new THREE.Raycaster();
    expect(indexedCurveCandidates(curves, ray)).toBe(curves);
    invalidateCurvePickBounds(null as any);
    expect(true).toBe(true);
  });

  it("directAltCopy down ignores invalid host state", () => {
    const ref = <T,>(current: T) => ({ current });
    const wrap = { append: vi.fn() } as unknown as HTMLDivElement;
    vi.stubGlobal("document", { createElement: () => ({ style: {}, setAttribute: vi.fn(), remove: vi.fn(), textContent: "" }) });
    const host = {
      callbacksRef: ref({ onBeginDirectOrdinaryCopy: () => ({ ids: [], current: () => true, commit: vi.fn() }) }),
      downInfoRef: ref(null),
      exactBinding: ref(undefined),
      sessionRef: ref(null),
      panesRef: ref(new Map()),
      recordsRef: ref([]),
      curveRecordsRef: ref([]),
      modelRayAt: () => null,
      pointerOwner: { end: vi.fn() },
      pickCameraKey: () => "k",
      invalidateDirectAltCopy: vi.fn(),
    } as unknown as PointerFlowHost;
    const direct = installDirectAltCopy(host, wrap);
    const ev = { pointerId: 1, clientX: 0, clientY: 0, button: 0, altKey: true } as PointerEvent;
    expect(direct.down(ev)).toBeUndefined();
    vi.unstubAllGlobals();
  });
});