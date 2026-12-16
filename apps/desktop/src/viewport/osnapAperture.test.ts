import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { DEFAULT_AIDS } from "../app/constants";
import { findOsnapHit, type FindOsnapHitContext, type SnapCandidate, type SnapSegment } from "./osnap";

type Point = SnapCandidate["point"];
const end = (point: Point): SnapCandidate => ({ kind: "End", point });

function setup(perspective = false, four = false) {
  const camera = perspective
    ? new THREE.PerspectiveCamera(90, 1, 1, 100)
    : new THREE.OrthographicCamera(-5, 5, 5, -5, 1, 100);
  camera.position.z = 10;
  const preset = perspective ? "perspective" : "top";
  const rect = {left: 71, top: 39, width: 1000, height: 1000};
  const ctx: FindOsnapHitContext = {
    aids: {...DEFAULT_AIDS, osnap: true},
    panes: new Map([[preset, {camera, target: new THREE.Vector3()}]]),
    canvasWrapEl: {getBoundingClientRect: () => rect} as HTMLDivElement,
    layout: four ? "4view" : "single", options: undefined, snapCandidates: [],
  };
  function pick(candidates: SnapCandidate[], x = 0, y = 0) {
    ctx.snapCandidates = candidates;
    const cx = four ? (perspective ? 750 : 250) : 500;
    return findOsnapHit(rect.left + cx + x, rect.top + (four ? 250 : 500) + y, preset, ctx);
  }
  return {ctx, pick, camera};
}

describe("object snaps in the active pane's CSS pixels", () => {
  it.each([false, true])("does not let a front detail 4 px away steal the cursor or depend on a third depth (perspective=%s)", perspective => {
    const {pick} = setup(perspective);
    const target = end([0,0,0]);
    // Both projections show the same 4-pixel offset at depth 5.
    const front = end([.04,0,5]);
    const far = end([.12,0,-60]);
    for (const candidates of [[target, front], [front, target], [target, front, far]]) {
      expect(pick(candidates)?.point).toEqual(target.point);
    }
  });

  it("uses depth only for subpixel overlap, then distinguishes the same geometry on zoom", () => {
    const {pick, camera} = setup();
    const target = end([0,0,0]), front = end([.004,0,5]);
    expect(pick([target, front])?.point).toEqual(front.point);
    camera.zoom = 5;
    expect(pick([target, front])?.point).toEqual(target.point);
  });

  it("does not use depth to switch between different sides of the cursor", () => {
    const {pick} = setup();
    const left = end([-.04,0,0]), right = end([.041,0,6]);
    expect(pick([left,right])?.point).toEqual(left.point);
  });

  it("keeps a symmetric tie stable across candidate rebuilds", () => {
    const {pick} = setup();
    const left = end([-.02,0,0]), right = end([.02,0,0]);
    expect(pick([left,right])?.point).toEqual(pick([right,left])?.point);
  });

  it("rejects a point in the next pane even within the configured radius", () => {
    const {pick} = setup(false, true);
    const outside = end([5.02,0,0]), inside = end([4.82,0,0]);
    expect(pick([outside], 249)).toBeNull();
    expect(pick([outside,inside], 249)?.point).toEqual(inside.point);
    expect(pick([inside], 251)).toBeNull();
  });
});

describe("Perp on finite geometry", () => {
  const seg: SnapSegment = {a:[0,0,0], b:[2,0,0], closedCurve:false};
  function foot(prevPoint: Point, segment = seg, x = 0) {
    const {ctx, pick} = setup();
    ctx.prevPoint = prevPoint;
    ctx.snapSegments = [segment];
    ctx.aids.osnapFilters = {...DEFAULT_AIDS.osnapFilters, near: false, perp: true};
    return pick([], x);
  }
  it("does not relabel a clamped endpoint as a perpendicular", () => {
    expect(foot([-.2,1,0])).toBeNull();
    expect(foot([2.2,1,0], seg, 200)).toBeNull();
    expect(foot([0,1,0])).toMatchObject({kind:"Perp", point:[0,0,0]});
    expect(foot([1,1,0], seg, 100)).toMatchObject({kind:"Perp", point:[1,0,0]});
  });
  it("handles a 0.2 mm edge without comparing squared length to a linear tolerance", () => {
    const short: SnapSegment = {...seg, b:[.0002,0,0]};
    expect(foot([.0001,1,0],short)).toMatchObject({kind:"Perp",point:[.0001,0,0]});
    expect(foot([.0001,1,0],{...short,b:[0,0,0]})).toBeNull();
  });
});

describe("contests between discrete snap kinds", () => {
  const mid: SnapCandidate = {kind:"Mid",point:[0,0,0]};
  it("prefers a centred midpoint over an unrelated distant endpoint", () => {
    const {pick} = setup();
    for (const dx of [.11, .13]) {
      expect(pick([mid, end([dx,0,0])])).toMatchObject(mid);
    }
  });

  it("keeps the configured kind precedence in a tight neighbourhood without chaining", () => {
    const {pick} = setup();
    const nearEnd = end([.019,0,0]);
    expect(pick([mid, nearEnd])).toMatchObject(nearEnd);
    // Depth clustering cannot push the winner past the 2-pixel kind budget.
    expect(pick([mid, nearEnd, end([.022,0,1])])).toMatchObject(nearEnd);
    const almost: SnapCandidate = {kind:"Point",point:[.019,0,0]};
    expect(pick([mid, almost, end([.038,0,0])])).toMatchObject(almost);
  });

  it("does not let an arbitrary point along a segment steal a discrete snap", () => {
    const {ctx, pick} = setup();
    ctx.snapSegments = [{a:[-1,0,0], b:[1,0,0], closedCurve:false}];
    const target = end([.1,0,0]);
    expect(pick([target])).toMatchObject(target);
    ctx.aids.osnapFilters = {...DEFAULT_AIDS.osnapFilters, end:false};
    expect(pick([target])).toMatchObject({kind:"Near",point:[0,0,0]});
  });
});
