import * as THREE from "three";
import type { CameraPreset, RhinoOptionsState } from "../types/blueprint";
import { gridStrips } from "./gridStrips";
import { finiteOr } from "./constants";
import type { CPlaneState } from "./cplane";
import { cplaneZAxis, effectiveCPlaneForPane } from "./cplane";

/** Orient a grid/axes group onto a construction plane (origin + X/Y basis). */
export function orientToCPlane(group: THREE.Group, cplane: CPlaneState): void {
  const x = new THREE.Vector3(cplane.xAxis[0], cplane.xAxis[1], cplane.xAxis[2]).normalize();
  const zRaw = cplaneZAxis(cplane);
  const z = new THREE.Vector3(zRaw[0], zRaw[1], zRaw[2]).normalize();
  const y = new THREE.Vector3().crossVectors(z, x).normalize();
  const basis = new THREE.Matrix4().makeBasis(x, y, z);
  group.quaternion.setFromRotationMatrix(basis);
  group.position.set(cplane.origin[0], cplane.origin[1], cplane.origin[2]);
}

/** Draw the same native construction-grid resident on the pane's effective
 * picking plane. Keep explicit planes and the shared world grid intact outside
 * the draw (including offscreen capture). Adaptive world-grid offsets are
 * projected onto the elevation plane; grid geometry and scale are reused. */
export function withPaneCPlaneGrid<T>(grid:THREE.Group|null,raw:CPlaneState,preset:CameraPreset,draw:()=>T):T {
  const plane=effectiveCPlaneForPane(raw,preset);
  if(!grid?.visible||plane===raw)return draw();
  const position=grid.position.clone(),quaternion=grid.quaternion.clone();
  orientToCPlane(grid,plane);
  const normal=new THREE.Vector3(...cplaneZAxis(plane));
  grid.position.copy(position).addScaledVector(normal,-position.dot(normal));
  try{return draw();}
  finally{grid.position.copy(position);grid.quaternion.copy(quaternion);grid.updateMatrixWorld(true);}
}

/* CPlane grid built from live RhinoOptionsState.grid (count/minorSpacing/majorEvery).
   size = count * minorSpacing so grid spacing == minorSpacing. When a
   CPlane is given the grid is oriented/positioned on that plane. */
import type { DisplayMode } from "../types/blueprint";

export function buildCPlaneGrid(
  grid: RhinoOptionsState["grid"] | undefined,
  light: boolean,
  cplane?: CPlaneState,
  displayMode?: DisplayMode,
): THREE.Group {
  const group = new THREE.Group();
  group.name = "RhinoCPlaneGrid";
  const count = THREE.MathUtils.clamp(Math.round(finiteOr(grid?.count, 140)) || 140, 10, 600);
  const minorSpacing = finiteOr(grid?.minorSpacing, 1) > 0 ? finiteOr(grid?.minorSpacing, 1) : 1;
  const majorEvery = Math.max(1, Math.round(finiteOr(grid?.majorEvery, 10)) || 10);
  const size = count * minorSpacing;
  const minor = gridStrips(size, count, light ? 0xc3ccd6 : 0x252a33);
  minor.rotation.x = Math.PI / 2;
  minor.position.z = -0.02;
  minor.name = "grid-minor";
  const minorMat = minor.material;
  // Test against opaque models, but never let transparent guides occlude
  // one another. Sort explicitly instead of by camera distance to each center.
  minor.renderOrder = -2;
  minorMat.opacity =
    displayMode === "rendered" ? 0.065 : displayMode === "shaded" ? 0.23 : light ? 0.55 : 0.55;
  group.add(minor);
  const majorDiv = Math.max(1, Math.round(count / majorEvery));
  const major = gridStrips(size, majorDiv, light ? 0x8fa0b3 : 0x313845);
  major.rotation.x = Math.PI / 2;
  major.position.z = -0.01;
  major.name = "grid-major";
  const majorMat = major.material;
  major.renderOrder = -1;
  majorMat.opacity =
    displayMode === "rendered" ? 0.155 : displayMode === "shaded" ? 0.46 : light ? 0.8 : 0.95;
  group.add(major);
  if (cplane) orientToCPlane(group, cplane);
  return group;
}

// Even fully transparent shadow fragments would otherwise write depth
// at the minor/major grid elevations when the camera orbits.
export function buildGroundShadowCatcher() {
  const shadowCatcher = new THREE.Mesh(
    new THREE.PlaneGeometry(600, 600),
    new THREE.ShadowMaterial({ opacity: 0.26, depthWrite: false }),
  );
  shadowCatcher.name = "GroundShadowCatcher";
  shadowCatcher.position.z = -0.01;
  shadowCatcher.receiveShadow = true;
  shadowCatcher.visible = false;
  shadowCatcher.renderOrder = -3;
  return shadowCatcher;
}

/* XYZ axes: red X, green Y, blue Z (visibility follows options.grid.showAxes) */
export function buildOriginAxes(): THREE.Group {
    const axesGroup = new THREE.Group();
    axesGroup.name = "RhinoAxes";
    const origin = new THREE.Vector3(0, 0, 0);
    const ax = new THREE.ArrowHelper(new THREE.Vector3(1, 0, 0), origin, 11, 0xd9534f, 1.5, 0.8);
    const ay = new THREE.ArrowHelper(new THREE.Vector3(0, 1, 0), origin, 11, 0x5cb85c, 1.5, 0.8);
    const az = new THREE.ArrowHelper(new THREE.Vector3(0, 0, 1), origin, 11, 0x3d7bd9, 1.5, 0.8);
    axesGroup.add(ax, ay, az);
  return axesGroup;
}
