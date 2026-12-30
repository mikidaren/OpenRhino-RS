import * as THREE from "three";
import { describe, it, expect } from "vitest";
import type { SnapCandidate } from "./osnap";
import type { SnapSegment } from "./osnap";
import {
  marqueeRectFromState,
  pointInMarqueeRect,
  bboxCornersWorld,
  segmentIntersectsMarquee,
  marqueeEdgeTest,
  computeMarqueeCurveSelection,
  computeMarqueeMeshSelection,
} from "./marqueeSelect";
import {
  prepareSnapPointIndex,
  visitSnapPointAperture,
  aperturePlanes,
  takePackedSnapIndex,
} from "./snapPointIndex";
import {
  shareSegmentRun,
  prepareSegmentIndex,
  hasSnapSegments,
  closedSegments,
  visitSegmentAperture,
  segmentAperture,
} from "./snapSegmentIndex";
import {
  polarGuideAngles,
  activeSmartPoints,
  registerSmartPoint,
  smartPointKeyFor,
  SmartPointDwellTracker,
  buildSmartTrackGuideSegments,
  computeSmartTrackSnap,
} from "./smartTrack";

describe("viewportSnapMarqueeAudit", () => {
  it("marqueeRectFromState sanitizes non-finite input", () => {
    const r = marqueeRectFromState({ startX: NaN, startY: 1, curX: 5, curY: Infinity } as any);
    expect(Number.isFinite(r.left)).toBe(true);
    expect(Number.isFinite(r.right)).toBe(true);
    expect(Number.isFinite(r.top)).toBe(true);
    expect(Number.isFinite(r.bottom)).toBe(true);
    expect(r.windowSelect).toBe(true);
  });

  it("pointInMarqueeRect rejects invalid inputs", () => {
    expect(pointInMarqueeRect(null as any, null as any)).toBe(false);
    expect(pointInMarqueeRect({ x: 1, y: 2 }, { left: 0, top: 0, right: 3, bottom: 3, windowSelect: true })).toBe(true);
    expect(pointInMarqueeRect({ x: Infinity, y: 2 }, { left: 0, top: 0, right: 3, bottom: 3, windowSelect: true })).toBe(false);
  });

  it("bboxCornersWorld guards malformed records", () => {
    expect(bboxCornersWorld(null as any)).toEqual([]);
    const obj = new THREE.Object3D();
    const box = new THREE.Box3(new THREE.Vector3(0, 0, 0), new THREE.Vector3(1, 1, 1));
    expect(bboxCornersWorld({ id: "m", object: obj, box } as any)).toHaveLength(8);
    const emptyBox = new THREE.Box3();
    expect(bboxCornersWorld({ id: "m2", object: obj, box: emptyBox } as any)).toEqual([]);
  });

  it("segmentIntersectsMarquee handles zero denominator", () => {
    const a = new THREE.Vector3(0, 0, 0);
    const b = new THREE.Vector3(1, 0, 0);
    const frustum = new THREE.Frustum();
    // Build a frustum from a simple projection matrix
    const cam = new THREE.OrthographicCamera(-2, 2, 2, -2, 1, 10);
    cam.position.set(0, 0, 5);
    cam.updateMatrixWorld();
    const view = new THREE.Matrix4().multiplyMatrices(cam.projectionMatrix, cam.matrixWorldInverse);
    frustum.setFromProjectionMatrix(view);
    expect(typeof segmentIntersectsMarquee(a, b, frustum)).toBe("boolean");
    expect(segmentIntersectsMarquee(null as any, b, frustum)).toBe(false);
    // coincident endpoints on plane boundary should not divide by zero
    const p = new THREE.Vector3(0, 0, 0);
    expect(() => segmentIntersectsMarquee(p, p.clone(), frustum)).not.toThrow();
  });

  it("marqueeEdgeTest rejects malformed point arrays", () => {
    const camera = new THREE.OrthographicCamera(-5, 5, 5, -5, 1, 20);
    camera.position.set(0, 0, 10);
    camera.updateMatrixWorld();
    const pane = { left: 0, top: 0, width: 100, height: 100 };
    const hit = marqueeEdgeTest({ startX: 30, startY: 30, curX: 70, curY: 70 } as any, camera, pane);
    expect(hit(null as any)).toBe(false);
    expect(hit([[1, 0, 0]] as any)).toBe(false);
    expect(hit([[1, 0, 0], [Infinity, 0, 0]] as any)).toBe(false);
    expect(hit([[1, 0, 0], [2, 0, 0]] as any)).toBe(true);
  });

  it("computeMarqueeCurveSelection guards null records", () => {
    const camera = new THREE.OrthographicCamera(-5, 5, 5, -5, 1, 20);
    camera.position.set(0, 0, 10);
    camera.updateMatrixWorld();
    const pane = { left: 0, top: 0, width: 100, height: 100 };
    expect(computeMarqueeCurveSelection(null as any, { startX: 0, startY: 0, curX: 10, curY: 10 } as any, camera, pane, null as any)).toEqual([]);
  });

  it("computeMarqueeMeshSelection guards null records", () => {
    const camera = new THREE.OrthographicCamera(-5, 5, 5, -5, 1, 20);
    camera.position.set(0, 0, 10);
    camera.updateMatrixWorld();
    const pane = { left: 0, top: 0, width: 100, height: 100 };
    expect(computeMarqueeMeshSelection(null as any, { startX: 0, startY: 0, curX: 10, curY: 10 } as any, camera, pane, null as any)).toEqual([]);
  });

  it("aperturePlanes rejects invalid panes", () => {
    const cam = new THREE.PerspectiveCamera();
    expect(aperturePlanes(cam as any, { left: 0, top: 0, width: 0, height: 100 } as any, 10, 10, 5)).toEqual([]);
    expect(aperturePlanes(cam as any, { left: 0, top: 0, width: 100, height: 100 } as any, NaN, 10, 5)).toEqual([]);
  });

  it("visitSnapPointAperture handles invalid pane by scanning all", () => {
    const cands: SnapCandidate[] = [{ point: [0, 0, 0], kind: "Point" } as any];
    const visited: SnapCandidate[] = [];
    const cam = new THREE.OrthographicCamera(-5, 5, 5, -5, 1, 20);
    cam.position.set(0, 0, 10);
    cam.updateMatrixWorld();
    const pane = { left: 0, top: 0, width: 0, height: 100 };
    visitSnapPointAperture(cands, cam as any, pane as any, 10, 10, 5, (c) => visited.push(c));
    expect(visited).toHaveLength(1);
  });

  it("prepareSnapPointIndex and takePackedSnapIndex guard invalid inputs", () => {
    prepareSnapPointIndex(null as any);
    expect(takePackedSnapIndex(null as any)).toBeNull();
    const cands: SnapCandidate[] = Array.from({ length: 200 }, (_, i) => ({ point: [i, 0, 0], kind: "Point" } as any));
    prepareSnapPointIndex(cands);
    const packed = takePackedSnapIndex(cands);
    expect(packed).not.toBeNull();
    expect(takePackedSnapIndex(cands)).toBeNull();
  });

  it("snap segment index helpers guard null and empty", () => {
    expect(hasSnapSegments(null as any)).toBe(false);
    expect(closedSegments(null as any)).toEqual([]);
    const segs: SnapSegment[] = [{ a: [0, 0, 0], b: [1, 0, 0], closedCurve: true } as any];
    expect(closedSegments(segs)).toEqual(segs.filter((s) => s.closedCurve));
    expect(() => shareSegmentRun(null as any, segs)).not.toThrow();
    expect(() => prepareSegmentIndex(null as any)).not.toThrow();
  });

  it("visitSegmentAperture guards invalid inputs", () => {
    const segs: SnapSegment[] = [{ a: [0, 0, 0], b: [1, 0, 0], closedCurve: false } as any];
    const hits: SnapSegment[] = [];
    expect(() => visitSegmentAperture(null as any, null as any, () => 1, 0, 0.1, (s) => hits.push(s))).not.toThrow();
    const cam = new THREE.OrthographicCamera(-5, 5, 5, -5, 1, 20);
    cam.position.set(0, 0, 10);
    cam.updateMatrixWorld();
    const ray = new THREE.Ray(new THREE.Vector3(0, 0, 10), new THREE.Vector3(0, 0, -1));
    visitSegmentAperture(segs, ray, () => NaN, 0, 0.1, (s) => hits.push(s));
    // no crash
    expect(Array.isArray(hits)).toBe(true);
  });

  it("segmentAperture handles NaN pixels", () => {
    const segs: SnapSegment[] = [{ a: [0, 0, 0], b: [1, 0, 0], closedCurve: false } as any];
    const ray = new THREE.Ray(new THREE.Vector3(0, 0, 10), new THREE.Vector3(0, 0, -1));
    const res = segmentAperture(segs, ray, NaN as any, 0, 0.1);
    expect(Array.isArray(res)).toBe(true);
  });

  it("polarGuideAngles covers non-divisor steps", () => {
    const a = polarGuideAngles(150);
    expect(a).toContain(0);
    expect(a).toContain(150);
    expect(a).toContain(300);
    const b = polarGuideAngles(179);
    expect(b.length).toBe(3);
  });

  it("activeSmartPoints guards null", () => {
    expect(activeSmartPoints(null as any)).toEqual([]);
  });

  it("registerSmartPoint dedupes and guards", () => {
    const sp = { id: "a", point: [0, 0, 0], enabled: true } as any;
    const arr = [sp];
    const out = registerSmartPoint(arr, { id: "b", point: [0, 0, 0] } as any, 8, 1e-3);
    expect(out).toHaveLength(1);
    expect(registerSmartPoint(null as any, sp)).toHaveLength(1);
  });

  it("smartPointKeyFor guards invalid", () => {
    expect(smartPointKeyFor(null as any)).toBe("NaN,NaN,NaN");
    expect(typeof smartPointKeyFor([1, 2, 3] as any)).toBe("string");
  });

  it("SmartPointDwellTracker handles zero dwell", () => {
    const t = new SmartPointDwellTracker(0);
    const sp = { id: "a", point: [0, 0, 0] } as any;
    const out = t.consider(sp, 100);
    expect(out).not.toBeNull();
  });

  it("buildSmartTrackGuideSegments guards null", () => {
    expect(buildSmartTrackGuideSegments(null as any)).toEqual([]);
  });

  it("computeSmartTrackSnap guards null points", () => {
    const res = computeSmartTrackSnap([0, 0, 0] as any, null as any, { enabled: true });
    expect(res.snapped).toBe(false);
  });
});
