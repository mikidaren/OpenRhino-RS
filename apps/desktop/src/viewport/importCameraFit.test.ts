import { expect, it } from "vitest";
import { Box3, Vector3 } from "three";
import { createPaneCameras, fitCameraToBounds } from "./cameraController";

function paneAt(aspect: number) {
  const canvas = Object.assign(new EventTarget(), {
    style: {}, clientWidth: 800, clientHeight: 600, getRootNode: () => new EventTarget(),
    setPointerCapture() {}, releasePointerCapture() {},
  });
  return createPaneCameras(canvas as unknown as HTMLElement, aspect).get("perspective")!;
}

it.each([1.5, 0.6])("frames a metre-scale import at survey coordinates, aspect %s", aspect => {
  const pane = paneAt(aspect);
  const center = new Vector3(40_000_000, 5_000_000, 3);
  const box = new Box3().setFromCenterAndSize(center, new Vector3(0.946, 1.201, 1.017));
  const original = box.clone();
  fitCameraToBounds(pane, box, false, aspect, "import");
  const camera = pane.camera;
  camera.updateMatrixWorld();
  expect(pane.target.equals(center)).toBe(true);
  let extent = 0;
  for (const x of [box.min.x, box.max.x]) for (const y of [box.min.y, box.max.y]) {
    for (const z of [box.min.z, box.max.z]) {
      const ndc = new Vector3(x, y, z).project(camera);
      extent = Math.max(extent, Math.abs(ndc.x), Math.abs(ndc.y));
      expect(Math.abs(ndc.z)).toBeLessThan(1);
    }
  }
  expect(extent).toBeGreaterThan(0.5);
  expect(extent).toBeLessThan(1);
  expect(box.equals(original)).toBe(true);
  fitCameraToBounds(pane, box, false, aspect);
  expect(camera.position.distanceTo(center)).toBeCloseTo(18);
});

it("respects orbit and near limits for details; points and large imports retain ordinary framing", () => {
  const pane = paneAt(1.5);
  const center = new Vector3();
  for (const side of [0, 0.01, 100]) {
    const box = new Box3().setFromCenterAndSize(center, new Vector3().setScalar(side));
    fitCameraToBounds(pane, box, false, 1.5);
    const ordinary = pane.camera.position.length();
    fitCameraToBounds(pane, box, false, 1.5, "import");
    const distance = pane.camera.position.length();
    if (side === 0.01) {
      expect(distance).toBeCloseTo(pane.controls.minDistance);
      expect(distance - side).toBeGreaterThan(pane.camera.near);
    } else expect(distance).toBeCloseTo(ordinary);
  }
});

it("fits and navigates large uncalibrated CAD extents without clipping or a fixed zoom ceiling",()=>{
  const canvas=Object.assign(new EventTarget(),{style:{},clientWidth:800,clientHeight:600,getRootNode:()=>new EventTarget(),setPointerCapture(){},releasePointerCapture(){}});
  const panes=createPaneCameras(canvas as unknown as HTMLElement,1.5);
  const box=new Box3(new Vector3(-600_000,0,0),new Vector3(3_400_000,1_200_000,0));
  for(const preset of ["top","perspective"] as const){
    const pane=panes.get(preset)!;
    fitCameraToBounds(pane,box,true,1.5);
    pane.camera.updateMatrixWorld();
    expect(pane.camera.position.distanceTo(pane.target)).toBeGreaterThan(2_000_000);
    expect(pane.controls.maxDistance).toBeGreaterThan(pane.camera.position.distanceTo(pane.target));
    expect(pane.camera.far).toBeGreaterThan(pane.camera.position.distanceTo(pane.target));
    for(const p of [box.min,box.max]){const ndc=p.clone().project(pane.camera);expect(Math.abs(ndc.x)).toBeLessThan(1);expect(Math.abs(ndc.y)).toBeLessThan(1);expect(Math.abs(ndc.z)).toBeLessThan(1);}
    if(preset==="top")expect(pane.viewHeight/pane.controls.maxZoom).toBeLessThanOrEqual(0.25);
    fitCameraToBounds(pane,new Box3(new Vector3(),new Vector3(2,2,2)),true,1.5);
    expect(pane.controls.maxDistance).toBe(2000);
  }
});
