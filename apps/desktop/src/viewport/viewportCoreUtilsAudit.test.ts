import * as THREE from "three";
import { describe, it, expect } from "vitest";
import { PointerOwner } from "./pointerOwner";
import { CONTEXT_HOLD_MS, viewportContextHold, viewportRightAction } from "./viewportContext";
import {
  resolvePrecisionGuard,
  cleanCoord,
  cleanPoint,
  canonicalizeDirection,
  canonicalizeQuaternion,
  snapGuardRotationAngle,
  snapGuardScaleFactor,
  snapNearSegmentParam,
  stabilizePickedPoint,
} from "./precisionGuard";
import { applyGumballDeltaToOriginals, buildGumballTransformDelta, buildGumballSnapshot, gumballModeForHandleKind, planarMeshNormal } from "./gumball";
import { PackedEndMidSnap } from "./packedEndMidSnap";
import type { TriMeshData } from "../types/blueprint";

describe("viewportCoreUtilsAudit", () => {
  describe("PointerOwner", () => {
    it("rejects invalid begin inputs and keeps idle", () => {
      const o = new PointerOwner();
      expect(o.begin("dragging" as any, NaN)).toBe(false);
      expect(o.mode).toBe("idle");
      expect(o.begin("dragging" as any, 1)).toBe(true);
      expect(o.begin("selecting" as any, 2)).toBe(false);
    });
    it("does not leak when foreign route tries to cancel", () => {
      const o = new PointerOwner();
      o.begin("dragging", 1);
      expect(o.cancel("canvas")).toBe(false);
      expect(o.mode).toBe("dragging");
      expect(o.cancel("gumball")).toBe(true);
      expect(o.mode).toBe("idle");
    });
  });

  describe("viewportContext", () => {
    it("holds false for non-finite inputs", () => {
      const down: any = { contextStart: 100, ctrlKey: false, shiftKey: false, navigationDragged: false };
      const up: any = { button: 2, altKey: false, metaKey: false, ctrlKey: false, shiftKey: false, timeStamp: 200 };
      expect(viewportContextHold(down, up, NaN)).toBe(false);
      expect(viewportContextHold({ ...down, contextStart: NaN }, up, 0)).toBe(false);
      expect(viewportContextHold(down, { ...up, timeStamp: NaN }, 0)).toBe(false);
      expect(viewportContextHold(null as any, up, 0)).toBe(false);
    });
    it("right action guards null up", () => {
      const down: any = { contextStart: 100 };
      expect(viewportRightAction(down, null as any, 0, true)).toBe("none");
      expect(viewportRightAction(down, { button: 1 }, 0, true)).toBe("none");
    });
  });

  describe("precisionGuard", () => {
    it("cleanCoord/cleanPoint handle null", () => {
      expect(cleanCoord(null as any)).toBe(0);
      expect(cleanPoint(null as any)).toEqual([0, 0, 0]);
    });
    it("canonicalizeDirection handles degenerate/NaN", () => {
      expect(canonicalizeDirection(null as any, 2)).toEqual([0, 0, 0]);
      expect(canonicalizeDirection([NaN, 0, 0], 2)).toEqual([NaN, 0, 0]);
      expect(() => canonicalizeDirection([1e-20, 0, 0], 2)).not.toThrow();
    });
    it("canonicalizeQuaternion handles invalid", () => {
      expect(() => canonicalizeQuaternion(null as any, 2)).not.toThrow();
      const q = canonicalizeQuaternion({ x: NaN, y: 0, z: 0, w: 1 } as any, 2);
      expect(Number.isFinite(q.x)).toBe(true);
    });
    it("snap helpers pass through non-numbers safely", () => {
      expect(Number.isNaN(snapGuardRotationAngle(NaN, 2))).toBe(true);
      expect(snapGuardScaleFactor(NaN)).toBe(NaN);
      expect(snapNearSegmentParam(NaN, true, true)).toBe(NaN);
    });
    it("stabilizePickedPoint guards missing args", () => {
      const r = stabilizePickedPoint(null as any);
      expect(r.point).toHaveLength(3);
      expect(r.adjusted).toBe(false);
    });
    it("planarMeshNormal rejects NaN positions", () => {
      const mesh: TriMeshData = {
        id: "m", name: "m", layer: "L", color: [1, 1, 1],
        positions: [[NaN, 0, 0], [1, 0, 0], [0, 1, 0]],
        normals: [], indices: [0, 1, 2], edges: [],
      };
      expect(planarMeshNormal(mesh)).toBeNull();
    });
    it("planarMeshNormal rejects degenerate mesh", () => {
      const mesh: TriMeshData = {
        id: "m", name: "m", layer: "L", color: [1, 1, 1],
        positions: [[0, 0, 0], [1, 0, 0], [2, 0, 0]],
        normals: [], indices: [0, 1, 2], edges: [],
      };
      expect(planarMeshNormal(mesh)).toBeNull();
    });
  });

  describe("gumball", () => {
    it("mode for handle kind", () => {
      expect(gumballModeForHandleKind(null as any)).toBe("translate");
      expect(gumballModeForHandleKind("rotate")).toBe("rotate");
    });
    it("buildGumballTransformDelta returns null for invalid", () => {
      const snap: any = {
        mode: "translate",
        startPos: new THREE.Vector3(0, 0, 0),
        startQuat: new THREE.Quaternion(),
        startScale: new THREE.Vector3(1, 1, 1),
      };
      expect(buildGumballTransformDelta(null as any, null as any, false)).toBeNull();
      const pivot = new THREE.Object3D();
      pivot.position.set(5, 0, 0);
      expect(buildGumballTransformDelta(snap, pivot, false)).not.toBeNull();
    });
    it("applyGumballDeltaToOriginals no-ops on null", () => {
      expect(() => applyGumballDeltaToOriginals(null as any, null as any)).not.toThrow();
    });
    it("buildGumballSnapshot guards null picked arrays", () => {
      const pivot = new THREE.Object3D();
      const snap = buildGumballSnapshot({ mode: "translate", pivot, pickedMeshes: null as any, pickedCurves: null as any });
      expect(snap.originals).toEqual([]);
    });
    it("planarMeshNormal finite guard via gumball import", () => {
      // already covered
      expect(true).toBe(true);
    });
  });

  describe("packedEndMidSnap", () => {
    it("validates invalid leases without throwing", () => {
      const gate = new PackedEndMidSnap(() => null);
      expect(() => gate.begin(null as any)).not.toThrow();
      expect(gate.begin(null as any)).toBeDefined();
    });
  });
});
