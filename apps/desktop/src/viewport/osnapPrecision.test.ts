import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { DEFAULT_AIDS } from "../app/constants";
import type { CurveData } from "../types/blueprint";
import { buildSnapCandidates, findOsnapHit, type SnapSegment } from "./osnap";

function line(id: string, x: number, z = 0): CurveData {
  return { id, kind: "Line", closed: false, points: [{ x, y: 0, z }, { x, y: 1, z }] };
}

function pick(curves: CurveData[], cursorX: number, halfWidth: number) {
  const camera = new THREE.OrthographicCamera(-halfWidth, halfWidth, halfWidth, -halfWidth, 0.1, 100);
  camera.position.z = 10;
  return findOsnapHit(cursorX, 500, "top", {
    aids: { ...DEFAULT_AIDS, osnap: true },
    panes: new Map([["top", { camera, target: new THREE.Vector3() }]]),
    canvasWrapEl: { getBoundingClientRect: () => ({ left: 0, top: 0, width: 1000, height: 1000 }) } as HTMLDivElement,
    layout: "single",
    options: undefined,
    snapCandidates: buildSnapCandidates([], curves, new Set()),
  });
}

describe("precise object snaps on parallel linework", () => {
  it("retains distinct 0.4 mm details in metres, not duplicate or hidden curves", () => {
    const curves = [line("a", 0), line("b", 0.0004), line("copy", 0), line("hidden", 0.0003)];
    const candidates = buildSnapCandidates([], curves, new Set(), new Set(["hidden"]));
    expect(candidates.filter(c => c.kind === "End")).toHaveLength(4);
    expect(candidates.filter(c => c.kind === "Mid")).toHaveLength(2);
    expect(pick(curves.slice(0, 2), 520, 0.01)).toMatchObject({ kind: "End", point: [0.0004, 0, 0] });
  });

  it("does not penalize the exact cursor hit for being farther from the centre on the same plane", () => {
    expect(pick([line("centre", 0), line("edge", 0.004)], 504, 0.5))
      .toMatchObject({ kind: "End", point: [0.004, 0, 0] });
  });

  it("still prefers the front endpoint when two depths coincide on screen", () => {
    expect(pick([line("back", 0), line("front", 0, 0.5)], 500, 0.5))
      .toMatchObject({ kind: "End", point: [0, 0, 0.5] });
  });
});

it("keeps drawing order at the Near 64-segment cutoff but admits a later closer segment", () => {
  const camera = new THREE.OrthographicCamera(-50, 50, 50, -50, 0.1, 100);
  camera.position.z = 10;
  const segment = (x: number, z: number): SnapSegment => ({
    a: [x, -1, z], b: [x, 1, z], closedCurve: false,
  });
  // Equal world distances; the last would win on pixels if it displaced an earlier tie.
  const snapSegments = [...Array.from({ length: 64 }, () => segment(1, 0)), segment(0, -1)];
  const near = () => findOsnapHit(500, 500, "top", {
    aids: { ...DEFAULT_AIDS, osnap: true, osnapFilters: { ...DEFAULT_AIDS.osnapFilters, near: true } },
    panes: new Map([["top", { camera, target: new THREE.Vector3() }]]),
    canvasWrapEl: { getBoundingClientRect: () => ({ left: 0, top: 0, width: 1000, height: 1000 }) } as HTMLDivElement,
    layout: "single", options: undefined, snapCandidates: [], snapSegments,
  });
  expect(near()).toMatchObject({ kind: "Near", point: [1, 0, 0] });
  snapSegments.push(segment(0, -0.5));
  expect(near()).toMatchObject({ kind: "Near", point: [0, 0, -0.5] });
});
