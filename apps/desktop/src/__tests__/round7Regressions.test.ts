import { describe, expect, it, vi } from "vitest";
import * as THREE from "three";
import { normalizePastedCommandText } from "../rhino/commandInputSanitize";
import { marqueeProjection } from "../viewport/marqueeMesh";
import { zoomTowardCursor } from "../viewport/cameraController";
import { createExactGroupInteractionV2 } from "../app/exactGroupEditV2";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";

describe("Round 7 regressions (Packages S/T)", () => {
  it("strips unquoted # and // comments per line while preserving quoted ones", () => {
    const pasted = [
      "Box 0,0,0 10,10,10 # create base box",
      "// full line comment",
      "# hash full line comment",
      'SetObjectName "part #1 // main" // trailing note',
      "Move 1,0,0",
    ].join("\r\n");
    expect(normalizePastedCommandText(pasted)).toBe(
      'Box 0,0,0 10,10,10; SetObjectName "part #1 // main"; Move 1,0,0',
    );
    expect(
      normalizePastedCommandText("SelColor Color=#ff0000\nPointLight Color=#fff2df # trailing"),
    ).toBe("SelColor Color=#ff0000; PointLight Color=#fff2df");
  });

  it("clamps marqueeProjection to pane bounds and updates camera matrixWorld", () => {
    const cam = new THREE.OrthographicCamera(-10, 10, 10, -10, 0.1, 100);
    cam.position.set(5, 0, 10);
    cam.lookAt(5, 0, 0);
    // Intentionally do NOT call cam.updateMatrixWorld() beforehand.
    const pane = { left: 100, top: 50, width: 200, height: 100 };
    const overflowing = { left: 50, top: 20, right: 350, bottom: 180, windowSelect: true };
    const clamped = { left: 100, top: 50, right: 300, bottom: 150, windowSelect: true };

    const matA = marqueeProjection(cam, pane, overflowing);
    const matB = marqueeProjection(cam, pane, clamped);
    expect(matA).not.toBeNull();
    expect(matB).not.toBeNull();
    expect(matA!.elements).toEqual(matB!.elements);

    // Ensure camera matrixWorld was updated so a world point at (5,0,0) projects to x=0.
    const center = new THREE.Vector3(5, 0, 0).applyMatrix4(matA!);
    expect(center.x).toBeCloseTo(0, 5);
    expect(center.y).toBeCloseTo(0, 5);
  });

  it("respects custom minZoom/maxZoom bounds in zoomTowardCursor", () => {
    const cam = new THREE.OrthographicCamera(-10, 10, 10, -10, 0.1, 100);
    cam.zoom = 1;
    const target = new THREE.Vector3(0, 0, 0);
    const anchor = new THREE.Vector3(0, 0, 0);

    zoomTowardCursor(cam, target, anchor, 0.001, 0.5, 4);
    expect(cam.zoom).toBe(4);

    zoomTowardCursor(cam, target, anchor, 1000, 0.5, 4);
    expect(cam.zoom).toBe(0.5);
  });

  it("notifies listeners when exactGroupEditV2 prunes a deleted ancestor group", () => {
    const edit = createExactGroupInteractionV2();
    const objects = [
      { id: "o-1", entityId: "e-1", owner: { kind: "model" }, mode: "normal", layer: null },
    ];
    const viewWithBoth = {
      documentId: "doc-1",
      revision: 1,
      documentGraph: {
        status: "ready",
        objects,
        layers: [],
        groups: [
          { id: "g-parent", name: "Parent", members: ["g-child"] },
          { id: "g-child", name: "Child", members: ["o-1"] },
        ],
        instances: [],
      },
    } as unknown as KernelReadProjectionV2;

    expect(edit.doubleClick(viewWithBoth, ["e-1"])?.kind).toBe("enter");
    expect(edit.current(viewWithBoth)).toBe("g-parent");
    expect(edit.doubleClick(viewWithBoth, ["e-1"])?.kind).toBe("enter");
    expect(edit.current(viewWithBoth)).toBe("g-child");

    const listener = vi.fn();
    const unsubscribe = edit.subscribe(listener);

    const viewChildOnly = {
      documentId: "doc-1",
      revision: 2,
      documentGraph: {
        status: "ready",
        objects,
        layers: [],
        groups: [{ id: "g-child", name: "Child", members: ["o-1"] }],
        instances: [],
      },
    } as unknown as KernelReadProjectionV2;

    expect(edit.current(viewChildOnly)).toBe("g-child");
    expect(listener).toHaveBeenCalledTimes(1);
    unsubscribe();
  });
});
