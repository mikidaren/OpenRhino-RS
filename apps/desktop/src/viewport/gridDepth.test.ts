import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { buildCPlaneGrid, buildGroundShadowCatcher } from "./grid";

describe("transparent construction guides", () => {
  it("keeps Shaded minor and major lines visible without writing depth", () => {
    const grid = buildCPlaneGrid(undefined, false, undefined, "shaded");
    const lines = grid.children as THREE.GridHelper[];
    expect(lines.map(line => line.material.opacity)).toEqual([0.23, 0.46]);
    for (const line of lines) {
      expect(line.material.depthTest).toBe(true);
      expect(line.material.depthWrite).toBe(false);
    }
    expect(lines[0].renderOrder).toBeLessThan(lines[1].renderOrder);
  });

  it("draws the shadow receiver before the grid without masking it at equal Z", () => {
    const catcher = buildGroundShadowCatcher();
    const grid = buildCPlaneGrid(undefined, false);
    catcher.position.z = grid.children[0].position.z;
    expect(catcher.receiveShadow).toBe(true);
    expect(catcher.material.depthTest).toBe(true);
    expect(catcher.material.depthWrite).toBe(false);
    expect(catcher.renderOrder).toBeLessThan(grid.children[0].renderOrder);
  });
});
