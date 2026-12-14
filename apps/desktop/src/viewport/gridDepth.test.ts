import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { buildCPlaneGrid, buildGroundShadowCatcher } from "./grid";

describe("transparent construction guides", () => {
  it("keeps Shaded minor and major lines visible without writing depth", () => {
    const grid = buildCPlaneGrid(undefined, false, undefined, "shaded");
    const lines = grid.children as THREE.Mesh<THREE.BufferGeometry, THREE.MeshBasicMaterial>[];
    expect(lines.map(line => line.material.opacity)).toEqual([0.23, 0.46]);
    for (const line of lines) {
      expect(line.material.depthFunc).toBe(THREE.LessDepth);
      expect(line.material.forceSinglePass).toBe(true);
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

it("keeps the same grid segments and layer elevations as the construction guides", () => {
  const grid = buildCPlaneGrid(undefined, false, undefined, "shaded");
  expect(grid.children.map(c => c.position.z)).toEqual([-0.02, -0.01]);
  for (const [index, divisions] of [140, 14].entries()) {
    const old = new THREE.GridHelper(140, divisions).geometry.getAttribute("position");
    const strip = (grid.children[index] as THREE.Mesh).geometry;
    expect(strip.index?.count).toBe(3 * old.count);
    const positions = strip.getAttribute("position");
    for (let i = 0; i < old.count; i++) {
      const point = new THREE.Vector3().fromBufferAttribute(old, i);
      for (const j of [2*i, 2*i+1]) {
        expect(new THREE.Vector3().fromBufferAttribute(positions, j).distanceTo(point)).toBeLessThan(1e-6);
      }
    }
  }
});

it("recomputes depth slope for the current pane on an inclined, scaled CPlane", () => {
  const grid = buildCPlaneGrid(undefined, false, {
    name:"Slope", origin:[4,6,10], xAxis:[1,0,0], yAxis:[0,.8,.6],
  }, "shaded");
  grid.scale.set(5,5,1);
  grid.updateMatrixWorld();
  const strip = grid.children[0] as THREE.Mesh<THREE.BufferGeometry, THREE.MeshBasicMaterial>;
  const shader = { uniforms:{}, vertexShader:"#include <project_vertex>" } as THREE.WebGLProgramParametersWithUniforms;
  const viewport = new THREE.Vector4();
  const renderer = { getCurrentViewport: (v:THREE.Vector4) => v.copy(viewport) } as THREE.WebGLRenderer;
  strip.material.onBeforeCompile(shader,renderer);
  for (const camera of [new THREE.PerspectiveCamera(45,1,.1,5000),new THREE.OrthographicCamera(-16,16,9,-9,.1,5000)]) {
    viewport.set(0,0,320,camera instanceof THREE.PerspectiveCamera ? 180 : 240);
    camera.position.set(40,-30,60);
    camera.lookAt(grid.position);
    camera.updateMatrixWorld();
    strip.onBeforeRender(renderer,new THREE.Scene(),camera,strip.geometry,strip.material,new THREE.Group());
    const params: THREE.Vector4 = shader.uniforms.gridViewportSlope.value;
    expect([params.x, params.y]).toEqual([viewport.z, viewport.w]);
    const origin = new THREE.Vector3().applyMatrix4(strip.matrixWorld).project(camera);
    for (const p of [new THREE.Vector3(1,0,0),new THREE.Vector3(0,0,1)]) {
      const delta = p.applyMatrix4(strip.matrixWorld).project(camera).sub(origin);
      expect(params.z * delta.x + params.w * delta.y).toBeCloseTo(delta.z, 11);
    }
  }
});
