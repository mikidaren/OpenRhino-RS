import { Matrix4, MeshStandardMaterial, type Camera, type DirectionalLight, type Group, type Mesh } from "three";

interface Lease {
  /** Only a camera-only drag of a static, authored scene may supply a key. */
  key: object;
  camera: Camera;
  sun: DirectionalLight;
  model: Group;
  records: readonly {object:Mesh}[];
}

const identity = new Matrix4();

function fixed(object: Mesh | Group) {
  return object.position.lengthSq() === 0 && object.quaternion.x === 0 && object.quaternion.y === 0 &&
    object.quaternion.z === 0 && object.quaternion.w === 1 &&
    object.scale.x === 1 && object.scale.y === 1 && object.scale.z === 1 &&
    object.matrixWorld.equals(identity);
}

function meshStamp(object: Mesh, model: Group) {
  const {material, geometry} = object;
  if (object.parent !== model || !fixed(object) || object.customDepthMaterial ||
      !(material instanceof MeshStandardMaterial) || material.transparent || material.alphaTest !== 0 ||
      material.displacementMap || material.alphaMap || material.map || material.clippingPlanes?.length) return;
  const index = geometry.index, position = geometry.getAttribute("position");
  if (!position || !("version" in position)) return;
  return {
    object, geometry, index, position, material,
    iv:index?.version, pv:position.version, side:material.side, shadowSide:material.shadowSide,
    wireframe:material.wireframe, lineWidth:material.wireframeLinewidth, layers:object.layers.mask,
    cast:object.castShadow, visible:object.visible && material.visible, frustumCulled:object.frustumCulled,
  };
}
type Caster = NonNullable<ReturnType<typeof meshStamp>>;

function sameCaster(c: Caster, object: Mesh, model: Group) {
  const {material,geometry} = object;
  return object === c.object && object.parent === model && fixed(object) &&
    material instanceof MeshStandardMaterial && material === c.material && geometry === c.geometry && !object.customDepthMaterial &&
    !material.transparent && material.alphaTest === 0 && !material.displacementMap && !material.alphaMap &&
    !material.map && !material.clippingPlanes?.length && geometry.index === c.index &&
    geometry.index?.version === c.iv && geometry.getAttribute("position") === c.position &&
    c.position.version === c.pv && material.side === c.side && material.shadowSide === c.shadowSide &&
    material.wireframe === c.wireframe && material.wireframeLinewidth === c.lineWidth &&
    object.layers.mask === c.layers && object.castShadow === c.cast &&
    (object.visible && material.visible) === c.visible && object.frustumCulled === c.frustumCulled;
}

function capture(frame: Lease) {
  const {sun, camera, model, records} = frame;
  const {shadow} = sun;
  if (!shadow.map || shadow.needsUpdate || !model.visible || !fixed(model)) return;
  const casters: Caster[] = [];
  for (const {object} of records) {
    const stamp = meshStamp(object,model);
    if (!stamp) return;
    casters.push(stamp);
  }
  return {
    frame:{...frame}, children:model.children.length, casters, map:shadow.map, shadow, shadowCamera:shadow.camera, shadowSize:shadow.mapSize.clone(),
    projection:shadow.camera.projectionMatrix.clone(), up:shadow.camera.up.clone(),
    sunMatrix:sun.matrixWorld.clone(), targetMatrix:sun.target.matrixWorld.clone(),
    sunLayers:sun.layers.mask, viewerLayers:camera.layers.mask,
  };
}

type Warm = NonNullable<ReturnType<typeof capture>>;

function same(frame: Lease, warm: Warm) {
  const {key, sun, camera, model, records} = frame, {shadow} = sun;
  return warm.frame.key === key && warm.frame.sun === sun && warm.frame.camera === camera &&
    warm.frame.model === model && warm.frame.records === records && warm.shadow === shadow &&
    warm.map === shadow.map && !shadow.needsUpdate && warm.shadowCamera === shadow.camera &&
    warm.shadowSize.equals(shadow.mapSize) && warm.projection.equals(shadow.camera.projectionMatrix) &&
    warm.up.equals(shadow.camera.up) && warm.sunLayers === sun.layers.mask && warm.viewerLayers === camera.layers.mask &&
    warm.sunMatrix.equals(sun.matrixWorld) && warm.targetMatrix.equals(sun.target.matrixWorld) &&
    model.visible && fixed(model) && warm.children === model.children.length && warm.casters.length === records.length &&
    warm.casters.every((caster,i) => sameCaster(caster,records[i].object,model));
}

/** A directional PCF map depends on the sun and world-space casters, not
 * the viewer position. Three still filters caster layers by the viewer.
 * Reuse only this map, for the duration of one synchronous draw. */
export function createSunOrbitReuse() {
  let warm: Warm | undefined;
  let epoch = 0;
  function invalidate() { warm = undefined; epoch++; }
  function render(frame: Lease | undefined, draw: () => void) {
    const previous = warm, issued = epoch;
    warm = undefined;
    if (!frame || !frame.sun.visible || !frame.sun.castShadow || !frame.sun.shadow.autoUpdate ||
        !frame.sun.layers.test(frame.camera.layers)) return draw();

    const {sun, model} = frame;
    sun.updateWorldMatrix(true,false);
    sun.target.updateWorldMatrix(true,false);
    model.updateWorldMatrix(true,false);
    if (!previous || !same(frame,previous)) {
      draw();
      if (issued === epoch) warm = capture(frame);
      return;
    }

    const shadow = sun.shadow, autoUpdate = shadow.autoUpdate;
    shadow.autoUpdate = false;
    try {
      draw();
      if (issued === epoch) warm = previous;
    } finally {
      shadow.autoUpdate = autoUpdate;
    }
  }
  return { invalidate, render };
}
