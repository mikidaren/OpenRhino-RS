import { expect, it } from "vitest";
import { OrthographicCamera, PerspectiveCamera } from "three";
import { OrbitControls } from "three/examples/jsm/controls/OrbitControls.js";
import { createQuadFrameGate } from "./quadFrameGate";
import { createCameraSettledCheck,captureRenderedCameraPoseV2 } from "./settledCamera";
import { settleCameraForExactPick } from "./cameraController";

it("requires a repeated pose and projection, including below OrbitControls' change threshold", () => {
  const settled = createCameraSettledCheck();
  const camera = new PerspectiveCamera();
  expect(settled(camera)).toBe(false);
  expect(settled(camera)).toBe(true);
  camera.position.x += 1e-6;
  expect(settled(camera)).toBe(false);
  expect(settled(camera)).toBe(true);
  camera.rotateY(1e-7);
  expect(settled(camera)).toBe(false);
  expect(settled(camera)).toBe(true);
  camera.zoom = 2;
  camera.updateProjectionMatrix();
  expect(settled(camera)).toBe(false);
  expect(settled(camera)).toBe(true);
  expect(settled(camera.clone())).toBe(false);
  expect(settled(new OrthographicCamera())).toBe(false);
});

it("ignores numerical noise but compares with the last changed pose, not a rolling sample", () => {
  const settled = createCameraSettledCheck();
  const camera = new OrthographicCamera();
  settled(camera);
  camera.position.x += 6e-10;
  expect(settled(camera)).toBe(true);
  camera.position.x += 6e-10;
  expect(settled(camera)).toBe(false);
});

it("draws through damping beyond the last controls change event, then sleeps and wakes", () => {
  const camera = new PerspectiveCamera();
  camera.position.set(2, 3, 95);
  const controls = new OrbitControls(camera);
  const gate = createQuadFrameGate(), settled = createCameraSettledCheck();
  let tick = 0, lastChange = 0, lastLive = 0, firstSkip = 0;
  controls.addEventListener("change", () => { lastChange = tick; gate.invalidate(); });
  controls.enableDamping = true;
  controls.dampingFactor = 0.09;
  controls.autoRotate = true;
  controls.update(1 / 60);
  controls.autoRotate = false;
  for (tick = 1; tick <= 400; tick++) {
    controls.update(1 / 60);
    const state = gate.take(tick * 16, !settled(camera));
    if (state === "live") lastLive = tick;
    if (state === "skip") { firstSkip = tick; break; }
  }
  expect(lastChange).toBeGreaterThan(0);
  expect(lastLive).toBeGreaterThan(lastChange);
  expect(firstSkip).toBe(lastLive + 2); // one settled frame before skipping
  gate.invalidate();
  expect(gate.take(++tick * 16, !settled(camera))).toBe("wake");
  camera.zoom = 2;
  camera.updateProjectionMatrix();
  expect(gate.take(++tick * 16, !settled(camera))).toBe("live");
});

it("a precise native picker freezes residual orbit damping at the visible pose, then leaves ordinary navigation enabled",()=>{
  const camera=new PerspectiveCamera();camera.position.set(2,3,95);
  const controls=new OrbitControls(camera);controls.enableDamping=true;controls.dampingFactor=.09;
  controls.autoRotate=true;controls.update(1/60);controls.autoRotate=false;
  const first=camera.position.clone();controls.update(1/60);expect(camera.position.equals(first)).toBe(false);
  const visible=camera.position.clone(),target=controls.target.clone(),rotation=camera.quaternion.clone();
  settleCameraForExactPick({camera,controls});
  expect(camera.position.equals(visible)).toBe(true);expect(camera.quaternion.equals(rotation)).toBe(true);
  expect(controls.target.equals(target)).toBe(true);expect(controls.enableDamping).toBe(true);
  for(let i=0;i<30;i++)controls.update(1/60);
  expect(camera.position.distanceTo(visible)).toBeLessThan(1e-9);
  expect(Math.abs(camera.quaternion.dot(rotation))).toBeGreaterThan(1-1e-12);
  controls.autoRotate=true;controls.update(1/60);expect(camera.position.distanceTo(visible)).toBeGreaterThan(.00001);
});

it("certifies only a fixed rendered pose within machine-roundoff bounds, never rolling camera drift",()=>{
  const camera=new PerspectiveCamera();camera.position.set(20,14,31);camera.updateMatrixWorld();
  const current=captureRenderedCameraPoseV2(camera);
  camera.position.x+=7.105427357601002e-15;camera.quaternion.x+=Number.EPSILON;camera.updateMatrixWorld();
  expect(current()).toBe(true);
  for(let i=0;i<3;i++){camera.position.x+=2e-10;camera.updateMatrixWorld();expect(current()).toBe(true);}
  // Two further individually small steps cross the original capture's absolute
  // threshold and cannot authorize a previously sampled visibility result.
  for(let i=0;i<3;i++){camera.position.x+=2e-10;camera.updateMatrixWorld();}
  expect(current()).toBe(false);
  const moved=captureRenderedCameraPoseV2(camera);
  camera.zoom=2;camera.updateProjectionMatrix();expect(moved()).toBe(false);
});
