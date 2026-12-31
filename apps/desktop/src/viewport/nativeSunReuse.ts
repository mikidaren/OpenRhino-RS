import * as T from "three";

// Shadow maps are drawn from the sun's camera. A viewer-only camera change
// does not change the directional PCF map, including native draw-only tiles.
// The visitor intentionally runs inside the actual body presentation scope.
function supportedCaster(o:T.Mesh) {
  const {geometry:g,material:m}=o;
  if (!(m instanceof T.MeshStandardMaterial) || m.transparent || m.opacity!==1 ||
      m.alphaTest!==0 || m.alphaHash || m.alphaToCoverage || m.map || m.alphaMap || m.displacementMap ||
      m.clippingPlanes?.length || o.customDepthMaterial || o.customDistanceMaterial ||
      m.onBeforeCompile!==T.Material.prototype.onBeforeCompile || o.onBeforeShadow!==T.Object3D.prototype.onBeforeShadow ||
      o.onBeforeRender!==T.Object3D.prototype.onBeforeRender || o.onAfterRender!==T.Object3D.prototype.onAfterRender ||
      o.onAfterShadow!==T.Object3D.prototype.onAfterShadow || (o as T.BatchedMesh).isBatchedMesh ||
      (o as T.InstancedMesh).isInstancedMesh || (o as T.SkinnedMesh).isSkinnedMesh ||
      g.morphAttributes.position?.length || g.groups.length ||
      !m.depthWrite || !m.depthTest || m.wireframe) return;
  return g.getAttribute("position") instanceof T.BufferAttribute;
}
function caster(o:T.Mesh) {
  if(!supportedCaster(o)) return;
  const {geometry:g}=o,m=o.material as T.MeshStandardMaterial;
  const p=g.getAttribute("position") as T.BufferAttribute,i=g.index;
  o.updateWorldMatrix(true,false);
  return {o,g,m,p,i,pv:p.version,iv:i?.version,world:o.matrixWorld.clone(),
    visible:m.visible,side:m.side,shadowSide:m.shadowSide,frustum:o.frustumCulled,
    start:g.drawRange.start,count:g.drawRange.count,bounds:g.boundingSphere?.clone()};
}
type Caster=NonNullable<ReturnType<typeof caster>>;
function sameCaster(a:Caster,o:T.Mesh){
  if(a.o!==o||!supportedCaster(o))return false;
  const {geometry:g}=o,m=o.material as T.MeshStandardMaterial;
  const p=g.getAttribute("position") as T.BufferAttribute,i=g.index;
  o.updateWorldMatrix(true,false);
  return a.g===g&&a.m===m&&a.p===p&&a.i===i&&a.pv===p.version&&a.iv===i?.version&&
    a.world.equals(o.matrixWorld)&&a.visible===m.visible&&a.side===m.side&&a.shadowSide===m.shadowSide&&
    a.frustum===o.frustumCulled&&a.start===g.drawRange.start&&a.count===g.drawRange.count&&
    (a.bounds ? !!g.boundingSphere&&a.bounds.equals(g.boundingSphere) : !g.boundingSphere);
}
function stamp(scene:T.Scene,camera:T.Camera,sun:T.DirectionalLight){
  const casters:Caster[]=[];
  let supported=true;
  scene.traverseVisible(o=>{
    if (!supported || !o.castShadow || !o.layers.test(camera.layers)) return;
    if (o instanceof T.Line || o instanceof T.Points || o instanceof T.Sprite) {supported=false;return;}
    if (!(o instanceof T.Mesh)) return;
    const c=caster(o);if(c)casters.push(c);else supported=false;
  });
  if (!supported) return;
  sun.updateWorldMatrix(true,false);sun.target.updateWorldMatrix(true,false);
  const s=sun.shadow;
  return {casters,sun,s,map:s.map,camera:s.camera,size:s.mapSize.clone(),projection:s.camera.projectionMatrix.clone(),
    sunWorld:sun.matrixWorld.clone(),target:sun.target.matrixWorld.clone(),up:s.camera.up.clone(),
    layers:camera.layers.mask,sunLayers:sun.layers.mask};
}
type Stamp=NonNullable<ReturnType<typeof stamp>>;
function same(a:Stamp,scene:T.Scene,camera:T.Camera,sun:T.DirectionalLight){
  const s=sun.shadow;
  sun.updateWorldMatrix(true,false);sun.target.updateWorldMatrix(true,false);
  if(a.sun!==sun||a.s!==s||!s.map||a.map!==s.map||a.camera!==s.camera||!a.size.equals(s.mapSize)||
    !a.projection.equals(s.camera.projectionMatrix)||!a.sunWorld.equals(sun.matrixWorld)||
    !a.target.equals(sun.target.matrixWorld)||!a.up.equals(s.camera.up)||a.layers!==camera.layers.mask||a.sunLayers!==sun.layers.mask)return false;
  let n=0,valid=true;
  scene.traverseVisible(o=>{
    if(!valid||!o.castShadow||!o.layers.test(camera.layers))return;
    if(o instanceof T.Line||o instanceof T.Points||o instanceof T.Sprite){valid=false;return;}
    if(o instanceof T.Mesh && (!a.casters[n]||!sameCaster(a.casters[n++],o)))valid=false;
  });
  return valid&&n===a.casters.length;
}
/** Only cache the actual directional depth pass, never colour/picks/geometry.
 * Unsupported dynamic casters stay on the renderer's normal path. */
export function createNativeSunReuse() {
  let warm:Stamp|undefined;
  let epoch=0,lastFrame:number|undefined;
  const invalidate=()=>{warm=undefined;epoch++;};
  function render(scene:T.Scene,camera:T.Camera,sun:T.DirectionalLight|undefined,draw:()=>void,renderCounter?:{frame:number}){
    // ViewCaptureToFile renders directly through this renderer. A different
    // submission can replace the shadow map without replacing its texture.
    const previous=lastFrame===renderCounter?.frame?warm:undefined,issued=epoch;warm=undefined;
    const submit=()=>{try{draw();}finally{lastFrame=renderCounter?.frame;}};
    if (scene.onBeforeRender!==T.Object3D.prototype.onBeforeRender || scene.onAfterRender!==T.Object3D.prototype.onAfterRender ||
        !sun?.visible || !sun.castShadow || !sun.shadow.autoUpdate || sun.shadow.needsUpdate ||
        !sun.layers.test(camera.layers)) {submit();return;}
    if (previous&&same(previous,scene,camera,sun)){
      sun.shadow.autoUpdate=false;
      try {submit();if(issued===epoch)warm=previous;}
      finally {sun.shadow.autoUpdate=true;}
    } else {
      submit();
      if(issued===epoch&&sun.shadow.map&&!sun.shadow.needsUpdate)warm=stamp(scene,camera,sun);
    }
  }
  return {render,invalidate};
}
