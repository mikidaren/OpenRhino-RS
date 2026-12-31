import {Box3,BufferGeometry,Color,Float32BufferAttribute,Group,Line,LineBasicMaterial,LineSegments,Points,PointsMaterial,Vector3,type Object3D} from "three";
import type {BlueprintPreviewVisual,PreviewXYZ} from "../types/blueprintPreviewVisual";
import {disposeObject} from "./constants";
const point3=(p:PreviewXYZ)=>new Vector3(p.x,p.y,p.z);
const red=new Color(0xd65c5c),green=new Color(0x2ed573);
const overlays=new WeakMap<Object3D,{visuals:readonly BlueprintPreviewVisual[];group:Group}>();
function geometry(values:readonly number[]) {
  return new BufferGeometry().setAttribute("position",new Float32BufferAttribute(new Float32Array(values),3));
}
function noPick<T extends Line|LineSegments|Points>(object:T):T {
  // Intentionally excluded from every CAD raycast, snap and authored object index.
  object.raycast=()=>{};return object;
}
/** One read-only visual per graph port, anchored near the native world origin
 * so local GPU offsets retain precision. These objects are scene siblings,
 * not the CAD model and never become standalone curves or meshes. */
export function buildBlueprintVisual(visual:BlueprintPreviewVisual):Group {
  const group=new Group();group.name=visual.id;
  const color=visual.accent?green:red;
  const markers: number[]=[],segments: number[]=[];
  if(visual.kind==="curve"){
    group.position.copy(point3(visual.origin));
    const positions=visual.positions.flatMap(t=>[...t]);
    if(positions.length)group.add(noPick(new Line(geometry(positions),new LineBasicMaterial({color}))));
  }else if(visual.kind==="points"){
    if(!visual.points.length)return group;
    const origin=point3(visual.points[0]);group.position.copy(origin);
    for(const p of visual.points)markers.push(...point3(p).sub(origin).toArray());
  }else{
    if(!visual.arrows.length)return group;
    const origin=point3(visual.arrows[0].base);group.position.copy(origin);
    const add=(a:Vector3,b:Vector3)=>segments.push(...a.toArray(),...b.toArray());
    for(const arrow of visual.arrows){
      const base=point3(arrow.base).sub(origin),d=point3(arrow.vector),length=Math.hypot(d.x,d.y,d.z);
      if(length===0){markers.push(...base.toArray());continue;}
      const tip=base.clone().add(d),axis=new Vector3(d.x/length,d.y/length,d.z/length);
      // Two pairs of wings make each 3-D arrowhead legible in any pane.
      // Only the visual glyph is computed here; its actual tip is base +
      // the exact Rust-evaluated vector, with no display-length normalization.
      const side=axis.clone().cross(Math.abs(axis.z)<0.9?new Vector3(0,0,1):new Vector3(0,1,0)).normalize();
      const up=axis.clone().cross(side).normalize();
      const neck=tip.clone().addScaledVector(axis,-0.2*length);
      add(base,tip);
      for(const direction of [side,up])for(const sign of [-1,1])add(tip,neck.clone().addScaledVector(direction,sign*0.1*length));
    }
  }
  if(markers.length)group.add(noPick(new Points(geometry(markers),new PointsMaterial({color,size:6,sizeAttenuation:false}))));
  if(segments.length)group.add(noPick(new LineSegments(geometry(segments),new LineBasicMaterial({color}))));
  return group;
}
export function syncBlueprintVisualOverlay(scene:Object3D|null,visuals?:readonly BlueprintPreviewVisual[]):void{
  if(!scene)return;
  const prior=overlays.get(scene);
  if(prior?.visuals===visuals)return;
  if(prior){scene.remove(prior.group);disposeObject(prior.group);overlays.delete(scene);}
  if(!visuals?.length)return;
  const group=new Group();group.name="TomoBlueprintReadOnlyVisuals";
  for(const visual of visuals)group.add(buildBlueprintVisual(visual));
  scene.add(group);overlays.set(scene,{visuals,group});
}

/** Camera extents see the visible preview, without creating selectable records. */
export function blueprintVisualBounds(scene:Object3D|null|undefined):Box3|null {
  const group=scene&&overlays.get(scene)?.group;
  return group?.visible?new Box3().setFromObject(group):null;
}
