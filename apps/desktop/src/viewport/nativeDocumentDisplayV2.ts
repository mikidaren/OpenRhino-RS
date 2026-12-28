import {mapSurface} from "../materials/mapping";
import {textureById} from "../materials/textures";
import * as THREE from "three";
import {meshMarqueeTest} from "./marqueeMesh";
import {computeMarqueeCurveSelection,marqueeRectFromState,type MarqueeState} from "./marqueeSelect";
import type {PaneRect} from "./osnap";
import type {DisplayMode} from "../types/blueprint";
import {styleExactPresentation,type ExactPresentationRole} from "./exactDisplayModes";
import {applyEditVeilToMaterial} from "./editIsolationStyle";
import type {KernelPointCacheV2,KernelCurveRenderCacheV2,KernelDisplayPlacementV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";

type RGBA=readonly [number,number,number,number];
type Owner=Readonly<{kind:"model"}|{kind:"definition";id:string}>;
type Row=Readonly<{id:string;owner:Owner;mode:string;layer:string;material:string|null;material_source:string}>;
type Layer=Readonly<{id:string;visible:boolean;locked:boolean;parent:string|null;material:string|null;color:RGBA}>;
type Material=Readonly<{id:string;render_material_id?:string|null;diffuse:RGBA;reflectivity?:number;reflection_glossiness?:number;face_bindings?:readonly (readonly [string,string])[];transparency:number}>;
export type DisplayGraphV2=Readonly<{
  layers:readonly Layer[]; materials:readonly Material[];
  definitions:readonly Readonly<{id:string;members:readonly string[]}>[];
  objects:readonly (Row&Readonly<{entityId:string}>)[];
  instances:readonly (Row&Readonly<{definition:string;metre_transform:readonly (readonly number[])[]}>) [];
  definitionViews:readonly Readonly<{objectId:string;cache:KernelRenderCacheV2|KernelCurveRenderCacheV2|KernelPointCacheV2}>[];
}>;
type Style=Readonly<{hidden:boolean;locked:boolean;color:RGBA;finish?:Material;transparency:number}>;
export type ExactNativeBlockHitV2=Readonly<{claimed:true;pick?:Readonly<{instanceId:string;objectId:string}>}>;
type BlockLeaf=Readonly<{instanceId:string;objectId:string;locked:boolean}>;
const claim=Object.freeze({claimed:true as const});
function visible(o:THREE.Object3D):boolean{
  const material=(o as THREE.Mesh).material;
  return o.visible&&(!material||(Array.isArray(material)?material.some(m=>m.visible):material.visible))&&(!o.parent||visible(o.parent));
}
function onCamera(camera:THREE.Camera,p:THREE.Vector3){
  const z=p.clone().project(camera).z;
  return Number.isFinite(z)&&Math.abs(z)<=1;
}
function pickNativeBlockLeaf(leaves:ReadonlyMap<THREE.Object3D,BlockLeaf>,occluders:readonly THREE.Object3D[],
    ray:THREE.Raycaster,camera:THREE.OrthographicCamera|THREE.PerspectiveCamera,
    ordinary:readonly THREE.Object3D[],radius:number):ExactNativeBlockHitV2|undefined {
  if(!Number.isFinite(radius)||radius<0)return;
  const registered=[...leaves.keys()].filter(visible);
  const blockers=[...occluders,...ordinary].filter(visible);
  if(!registered.length)return;
  const prior=ray.params.Line.threshold,priorPoint=ray.params.Points.threshold;ray.params.Points.threshold=radius;
  ray.params.Line.threshold=radius;
  try{
    const hits=ray.intersectObjects(registered,false).filter(h=>onCamera(camera,h.point));
    const hit=hits[0];
    if(!hit)return;
    const leaf=leaves.get(hit.object)!;
    const sameLeaf=(o:THREE.Object3D)=>{
      const sibling=leaves.get(o);
      return sibling?.instanceId===leaf.instanceId&&sibling.objectId===leaf.objectId;
    };
    const epsilon=Math.max(1e-6,hit.distance*1e-7);
    const occluded=(r:THREE.Raycaster,distance:number)=>r.intersectObjects(blockers,false)
      .some(h=>h.distance<=distance+epsilon&&!sameLeaf(h.object)&&onCamera(camera,h.point));
    if(occluded(ray,hit.distance))return;
    if(leaf.locked||hits.slice(1).some(h=>h.distance<=hit.distance+epsilon&&!sameLeaf(h.object)))return claim;
    if(hit.object instanceof THREE.Line){
      // For near-line clicks also inspect visibility at the actual rendered point.
      const p=hit.point.clone().project(camera);
      if(![p.x,p.y,p.z].every(v=>Number.isFinite(v)&&Math.abs(v)<=1))return claim;
      const actual=new THREE.Raycaster(undefined,undefined,ray.near,ray.far);
      actual.layers.mask=ray.layers.mask;
      actual.setFromCamera(new THREE.Vector2(p.x,p.y),camera);
      if(occluded(actual,actual.ray.origin.distanceTo(hit.point)))return claim;
    }
    return {claimed:true,pick:Object.freeze({instanceId:leaf.instanceId,objectId:leaf.objectId})};
  }finally{ray.params.Line.threshold=prior;ray.params.Points.threshold=priorPoint;}
}
/** A read-only drawing scope: identify the root occurrence, not an editable
 * body derived from its shared definition. Window includes all visible leaves;
 * Crossing includes an occurrence if any of its visible leaves intersects. */
function drawingMarquee(leaves:ReadonlyMap<THREE.Object3D,BlockLeaf>,area:MarqueeState,
    camera:THREE.Camera,pane:PaneRect):string[]{
  const rect=marqueeRectFromState(area),test=meshMarqueeTest(camera,pane,rect);
  const result=new Map<string,boolean>();
  for(const [object,leaf] of leaves){
    if(leaf.locked||!visible(object))continue;
    let hit=false;
    if(object instanceof THREE.Mesh){
      if(!object.geometry.boundingBox)object.geometry.computeBoundingBox();
      hit=test({id:leaf.instanceId,object,box:object.geometry.boundingBox!});
    }else if(object instanceof THREE.Line||object instanceof THREE.Points){
      const pos=object.geometry.getAttribute("position");
      const points=Array.from({length:pos.count},(_,i)=>[pos.getX(i),pos.getY(i),pos.getZ(i)] as const);
      hit=computeMarqueeCurveSelection([{id:leaf.instanceId,object,points}],area,camera,pane,new Set()).length>0;
    }
    const prior=result.get(leaf.instanceId);
    result.set(leaf.instanceId,prior===undefined?hit:rect.windowSelect?prior&&hit:prior||hit);
  }
  return [...result].filter(([,hit])=>hit).map(([id])=>id);
}
const defaultColor:RGBA=[187,199,218,0],budget=4096;
const axis=(v:{x:number;y:number;z:number})=>new THREE.Vector3(v.x,v.y,v.z);
function placement(p:KernelDisplayPlacementV2){
  return new THREE.Matrix4().makeBasis(axis(p.x_axis),axis(p.y_axis),axis(p.normal)).setPosition(axis(p.origin));
}
function position(rows:KernelRenderCacheV2["positions"]){
  return new THREE.Float32BufferAttribute(rows.flatMap(p=>[...p]),3);
}

/** Only Three caches. The already validated Rust graph remains the owner of
 * each reference; a definition is not inserted into the root pick registry. */
export function nativeDocumentDisplayV2(graph:DisplayGraphV2,surface:THREE.MeshStandardMaterial,wire:THREE.LineBasicMaterial,initialMode:DisplayMode="shaded",visibility?:import("../scenes/model").Visibility){
  const root=new THREE.Group(),occluders:THREE.Mesh[]=[];
  const leaves=new Map<THREE.Object3D,BlockLeaf>();
  const instanceRoots=new Map<string,THREE.Group>();
  const instanceDrawables=new Map<string,{object:THREE.Mesh|THREE.Line|THREE.LineSegments|THREE.Points;resting:THREE.Material}[]>();
  const dynamicMaterials=new Map<THREE.Object3D,THREE.Material>();
  let selectedInstances:ReadonlySet<string>=new Set();
  let isolatedInstances:ReadonlySet<string>|undefined;
  root.name="Exact native block instances";
  const layers=new Map(graph.layers.map(x=>[x.id,x])),materials=new Map(graph.materials.map(x=>[x.id,x]));
  const defs=new Map(graph.definitions.map(x=>[x.id,x])),objects=new Map(graph.objects.map(x=>[x.id,x]));
  const instances=new Map(graph.instances.map(x=>[x.id,x])),views=new Map(graph.definitionViews.map(x=>[x.objectId,x.cache]));
  const owners=new Map(graph.objects.filter(x=>x.owner.kind==="model").map(x=>[x.entityId,x]));
  const painted=new Map<string,Map<string,Material>>();
  for(const m of graph.materials)for(const [object,face] of m.face_bindings??[]){
    const overrides=painted.get(object)??new Map<string,Material>();
    overrides.set(face,m);
    painted.set(object,overrides);
  }
  const usedGeometry=new Set<THREE.BufferGeometry>(),usedMaterial=new Set<THREE.Material>();
  const roles=new Map<THREE.Material,{kind:ExactPresentationRole;opacity:number}>();
  let mode=initialMode;
  const surfaces=new Map<string,THREE.MeshStandardMaterial>(),wires=new Map<string,THREE.LineBasicMaterial>();
  const reusable=new Map<string,{fill?:THREE.BufferGeometry;lines:THREE.BufferGeometry;placement:THREE.Matrix4;chain:boolean;point?:boolean}>();
  let count=0,complete=true;
  function style(row:Row,parent?:Style):Style{
    const layer=layers.get(row.layer);
    let hidden=!(visibility?.objects?.[row.id]??(row.mode!=="hidden"))||!!parent?.hidden,locked=row.mode==="locked"||!!parent?.locked;
    for(let x=layer,n=0;x&&n<64;x=x.parent===null?undefined:layers.get(x.parent),n++){
      hidden||=!(visibility?.layers?.[x.id]??x.visible);locked||=x.locked;
    }
    const source=row.material_source;
    if(source==="parent"&&parent)return {...parent,hidden,locked};
    const material=materials.get((source==="object"?row.material:layer?.material)??"");
    const color=material?.diffuse??layer?.color??defaultColor;
    return {hidden,locked,color,finish:material,transparency:Math.max(0,Math.min(1,material?.transparency??color[3]/255))};
  }
  function material(s:Style,fill:boolean,curve=false){
    const {color:[r,g,b],transparency}=s,key=[r,g,b,transparency,curve,s.finish?.id].join(",");
    const color=new THREE.Color().setRGB(r/255,g/255,b/255,THREE.SRGBColorSpace);
    if(fill){
      let mat=surfaces.get(key);if(mat)return mat;
      mat=surface.clone();mat.color=color;
      if(s.finish){
        mat.metalness=THREE.MathUtils.clamp(s.finish.reflectivity??0,0,1);
        mat.roughness=THREE.MathUtils.clamp(1-(s.finish.reflection_glossiness??.25),.04,1);
        mat.userData.authoredFinish=true;
        const tile=textureById(s.finish.render_material_id);
        if(tile)mapSurface(mat,tile);
      }
      roles.set(mat,{kind:"surface",opacity:1-transparency});
      styleExactPresentation(mat,mode,"surface",1-transparency);
      surfaces.set(key,mat);usedMaterial.add(mat);return mat;
    }
    let mat=wires.get(key);if(mat)return mat;
    mat=wire.clone();mat.color=color;
    roles.set(mat,{kind:curve?"curve":"edge",opacity:1-transparency});
    styleExactPresentation(mat,mode,curve?"curve":"edge",1-transparency);
    wires.set(key,mat);usedMaterial.add(mat);return mat;
  }
  function asset(id:string){
    const prior=reusable.get(id);if(prior)return prior;
    const v=views.get(id);if(!v)return;
    if("point" in v){
      const lines=new THREE.BufferGeometry().setAttribute("position",position([[0,0,0]]));
      usedGeometry.add(lines);
      const found={lines,placement:new THREE.Matrix4().makeTranslation(v.point.x,v.point.y,v.point.z),chain:false,point:true,fill:undefined};
      reusable.set(id,found);return found;
    }
    const chain="entityId" in v;
    const lines=new THREE.BufferGeometry().setAttribute("position",position(chain?v.positions:v.edges));
    const fill=chain?undefined:new THREE.BufferGeometry()
      .setAttribute("position",position(v.positions)).setAttribute("normal",position(v.normals)).setIndex([...v.indices]);
    usedGeometry.add(lines);if(fill)usedGeometry.add(fill);
    const found={fill,lines,placement:placement(v.placement),chain,point:false};reusable.set(id,found);return found;
  }
  function instance(holder:THREE.Group,item:DisplayGraphV2["instances"][number],parent?:Style,depth=0,rootId=item.id){
    if(++count>budget||depth>32){complete=false;return;}
    const inherited=style(item,parent);if(inherited.hidden)return;
    const def=defs.get(item.definition);if(!def){complete=false;return;}
    const body=new THREE.Group();body.name="Native block "+item.id;body.matrixAutoUpdate=false;
    if(depth===0)instanceRoots.set(item.id,body);
    const trackDrawable=(object:THREE.Mesh|THREE.Line|THREE.LineSegments|THREE.Points,resting:THREE.Material)=>{
      let list=instanceDrawables.get(rootId);
      if(!list){list=[];instanceDrawables.set(rootId,list);}
      list.push({object,resting});
    };
    const t=item.metre_transform;
    body.matrix.set(t[0][0],t[0][1],t[0][2],t[0][3],t[1][0],t[1][1],t[1][2],t[1][3],
      t[2][0],t[2][1],t[2][2],t[2][3],0,0,0,1);
    holder.add(body);
    for(const id of def.members){
      const child=instances.get(id);if(child){instance(body,child,inherited,depth+1,rootId);continue;}
      if(++count>budget){complete=false;return;}
      const member=objects.get(id);if(!member){complete=false;continue;}
      const appearance=style(member,inherited);if(appearance.hidden)continue;
      const geo=asset(id);if(!geo){complete=false;continue;}
      const local=new THREE.Group();local.matrixAutoUpdate=false;local.matrix.copy(geo.placement);body.add(local);
      const leaf={instanceId:rootId,objectId:id,locked:appearance.locked};
      if(geo.point){
        const base=material(appearance,false,true);
        const mat=new THREE.PointsMaterial({color:base.color,opacity:base.opacity,transparent:base.transparent,size:6,sizeAttenuation:false});
        usedMaterial.add(mat);
        const glyph=new THREE.Points(geo.lines,mat);local.add(glyph);leaves.set(glyph,leaf);trackDrawable(glyph,mat);continue;
      }
      if(geo.fill){
        const fillMat=material(appearance,true);
        const mesh=new THREE.Mesh(geo.fill,fillMat);local.add(mesh);occluders.push(mesh);
        leaves.set(mesh,leaf);trackDrawable(mesh,fillMat);
      }
      const lineMat=geo.chain?material(appearance,false,true):material(appearance,false);
      const line=geo.chain?new THREE.Line(geo.lines,lineMat):new THREE.LineSegments(geo.lines,lineMat);
      local.add(line);trackDrawable(line,lineMat);
      if(geo.chain)leaves.set(line,leaf);
    }
  }
  const refreshInstanceVisuals=()=>{
    for(const [obj,mat] of dynamicMaterials){mat.dispose();usedMaterial.delete(mat);void obj;}
    dynamicMaterials.clear();
    for(const [id,drawables] of instanceDrawables){
      const isSelected=selectedInstances.has(id);
      const isDimmed=isolatedInstances!==undefined&&!isolatedInstances.has(id);
      for(const {object,resting} of drawables){
        if(!isSelected&&!isDimmed){object.material=resting;continue;}
        const clone=resting.clone();
        clone.clippingPlanes=resting.clippingPlanes;
        if(isDimmed){
          applyEditVeilToMaterial(clone,object instanceof THREE.Line||object instanceof THREE.LineSegments||object instanceof THREE.Points);
        }else if(isSelected){
          if(clone instanceof THREE.MeshStandardMaterial){
            clone.color.setHex(0xffd43b);
            clone.emissive.setHex(0x4d3b00);
            clone.emissiveIntensity=0.55;
          }else if("color" in clone&&clone.color instanceof THREE.Color){
            clone.color.setHex(0xffd43b);
          }
          clone.needsUpdate=true;
        }
        object.material=clone;
        dynamicMaterials.set(object,clone);
        usedMaterial.add(clone);
      }
    }
  };
  for(const item of graph.instances)if(item.owner.kind==="model")instance(root,item);
  return {root,occluders,complete,
    instanceGroup:(id:string)=>instanceRoots.get(id),
    instanceBounds:(id:string)=>{
      const g=instanceRoots.get(id);if(!g)return null;
      g.updateWorldMatrix(true,true);
      const box=new THREE.Box3().setFromObject(g);
      return box.isEmpty()?null:box;
    },
    setSelectedInstances:(ids:ReadonlySet<string>)=>{selectedInstances=ids;refreshInstanceVisuals();},
    setIsolation:(activeIds?:ReadonlySet<string>)=>{isolatedInstances=activeIds;refreshInstanceVisuals();},
    drawingMarquee:(area:MarqueeState,camera:THREE.Camera,pane:PaneRect)=>drawingMarquee(leaves,area,camera,pane),
    pickInstance:(ray:THREE.Raycaster,camera:THREE.OrthographicCamera|THREE.PerspectiveCamera,
      ordinary:readonly THREE.Object3D[],radius:number)=>pickNativeBlockLeaf(leaves,occluders,ray,camera,ordinary,radius),
    bindFaces:(mesh:THREE.Mesh,cache:KernelRenderCacheV2,base:THREE.Material)=>{
      const overrides=painted.get(owners.get(cache.bodyId)?.id??"");
      if(!overrides?.size)return;
      const slots=[base],indices=new Map<string,number>();
      for(const [face,finish] of overrides){
        const m=material({hidden:false,locked:false,color:finish.diffuse,transparency:finish.transparency,finish},true);
        m.clippingPlanes=base.clippingPlanes;
        indices.set(face,slots.push(m)-1);
      }
      // Keep triangle ordinals stable for the Rust picker, coalesce contiguous runs.
      const geo=mesh.geometry;
      cache.triangleFaceIds.forEach((face,i)=>{
        const slot=indices.get(face)??0,last=geo.groups[geo.groups.length-1];
        if(last?.materialIndex===slot)last.count+=3;
        else geo.addGroup(3*i,3,slot);
      });
      mesh.material=slots;
    },
    modelStyle:(entityId:string)=>{const row=owners.get(entityId);return row?style(row):undefined;},
    material,
    setMode:(next:DisplayMode)=>{
      mode=next;
      for(const [mat,{kind,opacity}] of roles){
        if(mat instanceof THREE.MeshStandardMaterial&&!mat.userData.authoredFinish)mat.roughness=next==="rendered"?.42:.75;
        styleExactPresentation(mat,mode,kind,opacity);
      }
    },
    setClipping:(planes:THREE.Plane[])=>{for(const mat of usedMaterial){mat.clippingPlanes=planes;mat.needsUpdate=true;}},
    dispose:()=>{root.removeFromParent();leaves.clear();instanceRoots.clear();instanceDrawables.clear();for(const m of dynamicMaterials.values())m.dispose();dynamicMaterials.clear();for(const g of usedGeometry)g.dispose();for(const m of usedMaterial)m.dispose();},
  };
}
