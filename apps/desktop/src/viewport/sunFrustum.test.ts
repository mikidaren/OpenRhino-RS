import { expect, it } from "vitest";
import { DirectionalLight, Vector3 } from "three";
import { sunFrustum } from "./sunFrustum";

function check(bottom: number, top: number, degrees: number) {
  const el = degrees * Math.PI / 180;
  const az = -35 * Math.PI / 180;
  const sun = new Vector3(Math.cos(el)*Math.cos(az), Math.cos(el)*Math.sin(az), Math.sin(el));
  const fit = sunFrustum(30, bottom, top, el);
  const light = new DirectionalLight();
  light.target.position.z = fit.targetZ;
  light.position.copy(light.target.position).addScaledVector(sun, fit.r);
  light.target.updateMatrixWorld();
  light.updateMatrixWorld();
  const camera = light.shadow.camera;
  Object.assign(camera, {left: -fit.half, right: fit.half, top: fit.half, bottom: -fit.half, near: fit.near, far: fit.far});
  camera.updateProjectionMatrix();
  light.shadow.updateMatrices(light);
  const inside = (p: Vector3) => {
    for (const n of p.clone().project(camera).toArray()) expect(Math.abs(n)).toBeLessThan(1);
  };
  for (const x of [-10, 10]) for (const y of [-10, 10]) for (const z of [bottom, top]) {
    const p = new Vector3(x, y, z);
    inside(p);
    const hit = p.clone().addScaledVector(sun, (Math.min(-0.01, bottom - 0.02) - z) / sun.z);
    if (Math.max(Math.abs(hit.x), Math.abs(hit.y)) <= 300) inside(hit);
  }
  return fit;
}

it("contains the 176 m tower and its ground shadow", () => { check(0, 176, 50); });
it("retains the low-rise frustum", () => {
  expect(check(0, 10, 50)).toEqual({half:45, r:100, targetZ:0, near:1, far:235});
});
it("covers deep foundations and distant ground receivers", () => {
  check(-180, -4, 50);
  check(800, 820, 88);
});
it("stays bounded near the horizon", () => {
  const fit = check(0, 176, 0.0001);
  expect(fit.half).toBeLessThan(150);
  expect(fit.far).toBeLessThan(1000);
});
