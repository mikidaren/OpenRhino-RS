import {Box3,BufferGeometry,Color,DoubleSide,Float32BufferAttribute,Group,Line,LineBasicMaterial,LineSegments,Mesh,MeshBasicMaterial,Points,PointsMaterial,Vector3,type Object3D} from "three";
import type {BlueprintPreviewVisual,PreviewXYZ} from "../types/blueprintPreviewVisual";
import {disposeObject} from "./constants";
const point3=(p:PreviewXYZ)=>new Vector3(p.x,p.y,p.z);
const red=new Color(0xd65c5c),green=new Color(0x2ed573);
const overlays=new WeakMap<Object3D,{visuals:readonly BlueprintPreviewVisual[];group:Group}>();
function geometry(values:readonly number[]) {
  return new BufferGeometry().setAttribute("position",new Float32BufferAttribute(new Float32Array(values),3));
}
function noPick<T extends Line|LineSegments|Points|Mesh>(object:T):T {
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
  }else if(visual.kind==="curves"){
    // One logical source port may retain many independently placed exact
    // curves (native longest-list matching). Never produce authored records.
    for(const curve of visual.curves){
      const child=new Group();child.position.copy(point3(curve.origin));group.add(child);
      if(curve.positions.length)child.add(noPick(new Line(geometry(curve.positions.flatMap(p=>[...p])),new LineBasicMaterial({color}))));
    }
  }else if(visual.kind==="points"){
    if(!visual.points.length)return group;
    const origin=point3(visual.points[0]);group.position.copy(origin);
    for(const p of visual.points)markers.push(...point3(p).sub(origin).toArray());
  }else if(visual.kind==="mesh"){
    if(!visual.points.length)return group;
    const origin=point3(visual.points[0]);group.position.copy(origin);
    const data=visual.points.flatMap(p=>point3(p).sub(origin).toArray());
    if(visual.triangles.length)group.add(noPick(new Mesh(geometry(data).setIndex([...visual.triangles]),
      new MeshBasicMaterial({color,side:DoubleSide,transparent:true,opacity:0.45,depthWrite:false}))));
    if(visual.edges.length)group.add(noPick(new LineSegments(geometry(data).setIndex([...visual.edges]),new LineBasicMaterial({color}))));
  }else if(visual.kind==="topology"){
    // Batch by source member and keep the high-precision world anchor. The
    // face patch is the native trimmed-face display, not an authoring Mesh.
    for(const member of visual.members){
      const child=new Group();child.position.copy(point3(member.origin));group.add(child);
      const data:number[]=[],indices:number[]=[];
      for(const item of member.items){
        if(visual.topologyKind==="edge"){
          for(let i=1;i<item.positions.length;i++)data.push(...item.positions[i-1],...item.positions[i]);
        }else{
          const offset=data.length/3;
          for(const p of item.positions)data.push(...p);
          for(const i of item.indices)indices.push(i+offset);
        }
      }
      if(visual.topologyKind==="edge")child.add(noPick(new LineSegments(geometry(data),new LineBasicMaterial({color}))));
      else if(visual.topologyKind==="vertex")child.add(noPick(new Points(geometry(data),new PointsMaterial({color,size:6,sizeAttenuation:false}))));
      else child.add(noPick(new Mesh(geometry(data).setIndex(indices),new MeshBasicMaterial({
        color,side:DoubleSide,transparent:true,opacity:0.45,depthWrite:false,polygonOffset:true,polygonOffsetFactor:-1,polygonOffsetUnits:-1,
      }))));
    }
  }else{
    if(!visual.arrows.length)return group;
    const origin=point3(visual.arrows[0].base);group.position.copy(origin);
    const add=(a:Vector3,b:Vector3)=>segments.push(...a.toArray(),...b.toArray());
    // Plane preview uses the same real vector receipt. The three
    // evaluator-ordered X/Y/normal axes have the familiar RGB colours.
    const planeAxes=visual.port==="plane"&&visual.arrows.length===3;
    const axisColors=[red,green,new Color(0x4e9be8)];
    for(const [i,arrow] of visual.arrows.entries()){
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
      if(planeAxes){
        group.add(noPick(new LineSegments(geometry(segments),new LineBasicMaterial({color:axisColors[i]}))));
        segments.length=0;
      }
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
