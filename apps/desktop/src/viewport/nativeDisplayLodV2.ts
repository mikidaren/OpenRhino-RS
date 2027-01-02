import * as T from "three";
import type {GraphicsQualitySettings} from "./graphicsQuality";

/** Existing draw-only tile or unbatched native solid. No topology is derived
 * from these presentation bounds; exact pick and Osnap residents stay intact. */
export type NativeLodPairV2=Readonly<{surface:T.Mesh;wire:T.LineSegments;
  /** Upper bound on one native member's radius in the display root frame. */
  maxMemberRadius?:number}>;

export function nativeLodMemberRadiusV2(surface:T.BufferGeometry,wire:T.BufferGeometry):number {
  if(!surface.boundingSphere)surface.computeBoundingSphere();
  if(!wire.boundingSphere)wire.computeBoundingSphere();
  if(!surface.boundingSphere||!wire.boundingSphere)return Infinity;
  const radius=surface.boundingSphere.clone().union(wire.boundingSphere).radius;
  return Number.isFinite(radius)&&radius>0?radius:Infinity;
}
export type NativeLodViewV2=Readonly<{camera:T.Camera;viewportHeightPx:number;quality:GraphicsQualitySettings;navigation?:boolean;selectedOccurrences?:boolean}>;

// Pair identities are recreated on the native projection/bucket change, never on camera motion.
// Keep actual bounds in the display root frame to avoid walking every body matrix each paint.
const pairBounds=new WeakMap<NativeLodPairV2,T.Sphere|null>();
const opaque=(m:T.Material)=>m.visible&&!m.transparent&&m.opacity===1&&m.colorWrite&&m.depthWrite&&m.depthTest&&
  !m.vertexColors&&!m.clippingPlanes?.length;

function sphereOf(object:T.Mesh|T.LineSegments,into:T.Sphere):boolean {
  const geometry=object.geometry;
  // The instanced bucket's bound is its active occurrence set, not its shared prototype.
  const instanced=object instanceof T.InstancedMesh;
  if(instanced&&!object.boundingSphere)return false;
  if(!instanced&&!geometry.boundingSphere)geometry.computeBoundingSphere();
  const bounds=instanced?object.boundingSphere:geometry.boundingSphere;
  if(!bounds||!(bounds.radius>0)||!Number.isFinite(bounds.radius))return false;
  object.updateWorldMatrix(true,false);
  into.copy(bounds).applyMatrix4(object.matrixWorld);
  return Number.isFinite(into.radius)&&into.center.toArray().every(Number.isFinite);
}

/** Conservative upper bound, accounting for actual projection zoom and nearest
 * possible camera-space depth. A near-plane crossing or unknown camera stays full.
 * Orthographic views have their own pixel height (including four-view panes). */
export function nativeProjectedDiameterV2(sphere:T.Sphere,camera:T.Camera,height:number,center=new T.Vector3(),memberRadius=sphere.radius):number {
  if(!(height>0)||!(sphere.radius>0)||!(memberRadius>0))return Infinity;
  const focal=Math.abs(camera.projectionMatrix.elements[5])*height;
  if(!Number.isFinite(focal)||!focal)return Infinity;
  if(camera instanceof T.OrthographicCamera)return memberRadius*focal;
  if(!(camera instanceof T.PerspectiveCamera))return Infinity;
  center.copy(sphere.center).applyMatrix4(camera.matrixWorldInverse);
  const depth=-center.z,r=sphere.radius;
  if(depth-r<=camera.near)return Infinity;
  // Off-axis projected extent may exceed the on-axis diameter. Use a
  // conservative ratio of the near and far possible point coordinates.
  return memberRadius*focal/(depth-r)*(1+(Math.max(Math.abs(center.x),Math.abs(center.y))+r)/(depth-r));
}

/** Each paint borrows flags only for the actual submitted native pair. A
 * selected/edited/transparent/uncertain fill never gets a simplified draw. An
 * explicitly marked whole selection may omit tiny edges only during navigation.
 * Nested passes can compose more restrictive masks without exposing hidden
 * model data or changing the original objects' visibility after rendering. */
export function renderNativeLodV2<TOutput>(pairs:Iterable<NativeLodPairV2>,view:NativeLodViewV2|undefined,
  protectedSurface:(surface:T.Mesh)=>boolean,draw:()=>TOutput,root:T.Group,
  navigationSelectedSurface?:(surface:T.Mesh)=>boolean):TOutput {
  if(!view?.quality.lodEnabled)return draw();
  const {camera,viewportHeightPx:height,quality}=view;
  const small=quality.lodSmallFeatureCullPx,edge=quality.lodEdgeCullPx;
  if(!Number.isFinite(small)||!Number.isFinite(edge)||height<=0)return draw();
  camera.updateMatrixWorld(true);
  root.updateWorldMatrix(true,false);
  const rootInverse=root.matrixWorld.clone().invert();
  const sphere=new T.Sphere(),wireSphere=new T.Sphere(),center=new T.Vector3();
  const restore:[NativeLodPairV2,boolean,boolean,boolean][]=[];
  try {
    for(const pair of pairs){
      const {surface,wire}=pair;
      const protectedDetail=protectedSurface(surface);
      const selectedEdges=protectedDetail&&view.navigation&&navigationSelectedSurface?.(surface);
      if(!surface.visible||!wire.visible||(protectedDetail&&!selectedEdges)||
        !(surface.material instanceof T.MeshStandardMaterial)||!(wire.material instanceof T.LineBasicMaterial)||
        !opaque(surface.material)||!opaque(wire.material)||surface.geometry.getAttribute("color"))continue;
      let bounds=pairBounds.get(pair);
      if(bounds===undefined){
        bounds=sphereOf(surface,sphere)&&sphereOf(wire,wireSphere)?sphere.union(wireSphere).applyMatrix4(rootInverse).clone():null;
        pairBounds.set(pair,bounds);
      }
      if(!bounds)continue;
      sphere.copy(bounds).applyMatrix4(root.matrixWorld);
      // All members must fit the threshold, even when a shared material or
      // Block tile spans a wide area. The tile bound supplies the nearest depth.
      const member=pair.maxMemberRadius===undefined?sphere.radius:pair.maxMemberRadius*root.matrixWorld.getMaxScaleOnAxis();
      const pixels=nativeProjectedDiameterV2(sphere,camera,height,center,member);
      if(selectedEdges){
        // Whole-object selection stays yellow and fully shaded. During a
        // camera gesture only, distant edge strokes use the existing
        // screen-space detail threshold; never hide fill or shadow casters.
        if(pixels<Math.min(16,edge)){
          restore.push([pair,surface.visible,wire.visible,surface.castShadow]);
          wire.visible=false;
        }
        continue;
      }
      if(pixels>=Math.max(small,edge))continue;
      restore.push([pair,surface.visible,wire.visible,surface.castShadow]);
      if(pixels<small)surface.visible=false;
      if(pixels<edge||!surface.visible){wire.visible=false;surface.castShadow=false;}
    }
    return draw();
  } finally {for(let i=restore.length-1;i>=0;i--){
    const [pair,fill,line,shadow]=restore[i];pair.surface.visible=fill;pair.wire.visible=line;pair.surface.castShadow=shadow;
  }}
}
