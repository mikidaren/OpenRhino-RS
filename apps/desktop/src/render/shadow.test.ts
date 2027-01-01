import { expect, it } from "vitest";
import { Box3, OrthographicCamera, PerspectiveCamera, Vector3 } from "three";
import { fitShadow, shadowResolution } from "./shadow";

function sun() {
  const light = new OrthographicCamera(-2000, 2000, 2000, -2000, 1000, 7000);
  light.position.z = 4000;
  light.updateMatrixWorld();
  return light;
}
function perspective() {
  const camera = new PerspectiveCamera(60, 1, 0.1, 5000);
  camera.position.z = 10;
  camera.updateMatrixWorld();
  return camera;
}
const slab = new Box3(new Vector3(-1000, -1000, -0.1), new Vector3(1000, 1000, 0));
it("retains the visible part of a site even when all its corners are off screen", () => {
  const light = sun(),
    camera = perspective();
  fitShadow(light, camera, [slab], 2000);
  expect(light.right - light.left).toBeLessThan(14);
  expect(light.right).toBeGreaterThan(10 * Math.tan(Math.PI / 6));
  expect(slab.max.x).toBe(1000);
  const initial = light.projectionMatrix.clone();
  camera.position.x = 0.00001;
  camera.updateMatrixWorld();
  fitShadow(light, camera, [slab], 2000);
  expect(initial.equals(light.projectionMatrix)).toBe(true);
});
it("retains off-screen shadow casters, excluding distant non-overlapping towers", () => {
  const light = sun();
  const canopy = new Box3(new Vector3(-2, -1, 20), new Vector3(2, 1, 21));
  const distant = new Box3(new Vector3(600, 500, 0), new Vector3(700, 550, 500));
  fitShadow(light, perspective(), [slab, canopy, distant], 2000);
  expect(light.near).toBeLessThan(3979);
  expect(light.near).toBeGreaterThan(3970);
  expect(light.far).toBeGreaterThan(4000);
});
it("handles orthographic plans and an empty viewport", () => {
  const camera = new OrthographicCamera(-3, 3, 2, -2, 0.1, 50);
  camera.position.z = 8;
  camera.updateMatrixWorld();
  const light = sun();
  fitShadow(light, camera, [], 2000);
  expect(light.right).toBe(2000);
  fitShadow(light, camera, [slab], 2000);
  expect(light.right).toBeGreaterThan(3);
  expect(light.right).toBeLessThan(3.5);
  expect(light.top).toBeLessThan(2.3);
});

it("chooses a bounded shadow tier from the actual rendered pixel demand", () => {
  expect(shadowResolution(1024, 576, false)).toBe(2048);
  expect(shadowResolution(1600, 900, true)).toBe(2048);
  expect(shadowResolution(1600, 900, false)).toBe(4096);
  expect(shadowResolution(3840, 2160, false)).toBe(4096);
  expect(shadowResolution(NaN, 0, false)).toBe(2048);
});
it("uses the actual adapter accepted map resolution for stable light-space texel snapping", () => {
  const light = sun(), camera=perspective();
  camera.position.x = .00275;
  camera.updateMatrixWorld();
  fitShadow(light,camera,[slab],2000,2048);
  const width=light.right-light.left, oldCentre=(light.left+light.right)/2;
  fitShadow(light,camera,[slab],2000,4096);
  expect(light.right-light.left).toBeCloseTo(width);
  const centre=(light.left+light.right)/2;
  expect(centre/(width/4096)).toBeCloseTo(Math.round(centre/(width/4096)));
  expect(Math.abs(centre-oldCentre)).toBeLessThanOrEqual(width/2048+1e-8);
});
