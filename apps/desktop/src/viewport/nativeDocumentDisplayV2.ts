import {mapSurface} from "../materials/mapping";
import {textureById} from "../materials/textures";
import * as THREE from "three";
import {visibleNativeClipPrimitiveV2,sameNativeClipPlanesV2} from "./nativeClipVisibilityV2";
import {meshMarqueeTest,marqueeProjection} from "./marqueeMesh";
import {computeMarqueeCurveSelection,marqueeRectFromState,type MarqueeState} from "./marqueeSelect";
import {NativeOccurrenceBucketV2,canBatchNativeOccurrenceV2,nativeOccurrenceTileV2,nativeOccurrenceBufferBytesV2,NATIVE_OCCURRENCE_BUFFER_BUDGET_V2,type NativeBucketRowV2} from "./nativeOccurrenceBucketsV2";
import {NativeSelectedOccurrenceDrawV2,type SelectedOccurrenceDrawRowV2} from "./nativeSelectedOccurrenceDrawV2";
import type {PaneRect} from "./osnap";
import type {DisplayMode} from "../types/blueprint";
import {applyEmission} from "../materials/emission";
import {nativeLodMemberRadiusV2,type NativeLodPairV2} from "./nativeDisplayLodV2";
import {styleExactPresentation,type ExactPresentationRole} from "./exactDisplayModes";
import {applyEditVeilToMaterial} from "./editIsolationStyle";
import type {KernelPointCacheV2,KernelCurveRenderCacheV2,KernelDisplayPlacementV2,KernelRenderCacheV2} from "../app/kernelReadProjectionV2";

type RGBA=readonly [number,number,number,number];
type Owner=Readonly<{kind:"model"}|{kind:"definition";id:string}>;
type Row=Readonly<{id:string;owner:Owner;mode:string;layer:string;material:string|null;material_source:string}>;
type Layer=Readonly<{id:string;visible:boolean;locked:boolean;parent:string|null;material:string|null;color:RGBA}>;
type Material=Readonly<{id:string;render_material_id?:string|null;diffuse:RGBA;emission?:RGBA;reflectivity?:number;reflection_glossiness?:number;face_bindings?:readonly (readonly [string,string])[];transparency:number}>;
export type DisplayGraphV2=Readonly<{
  layers:readonly Layer[]; materials:readonly Material[];
  definitions:readonly Readonly<{id:string;members:readonly string[]}>[];
  objects:readonly (Row&Readonly<{entityId:string}>)[];
  instances:readonly (Row&Readonly<{definition:string;metre_transform:readonly (readonly number[])[]}>) [];
  definitionViews:readonly Readonly<{objectId:string;cache:KernelRenderCacheV2|KernelCurveRenderCacheV2|KernelPointCacheV2}>[];
}>;
type Style=Readonly<{hidden:boolean;locked:boolean;color:RGBA;finish?:Material;transparency:number}>;
export type ExactNativeBlockHitV2=Readonly<{claimed:true;pick?:Readonly<{instanceId:string;objectId:string}>}>;
type BlockLeaf=Readonly<{instanceId:string;instancePath:readonly string[];objectId:string;locked:boolean}>;
const occurrenceKey=(row:BlockLeaf|NativeBucketRowV2)=>JSON.stringify([row.instanceId,row.instancePath,row.objectId]);
const claim=Object.freeze({claimed:true as const});
function visible(o:THREE.Object3D):boolean{
  const material=(o as THREE.Mesh).material;
  return o.visible&&(!material||(Array.isArray(material)?material.some(m=>m.visible):material.visible))&&(!o.parent||visible(o.parent));
}
function onCamera(camera:THREE.Camera,p:THREE.Vector3){
  const z=p.clone().project(camera).z;
  return Number.isFinite(z)&&Math.abs(z)<=1;
}
function pickNativeBlockLeaf(registeredObjects:readonly THREE.Object3D[],resolve:(hit:THREE.Intersection)=>BlockLeaf|undefined,occluders:readonly THREE.Object3D[],
    ray:THREE.Raycaster,camera:THREE.OrthographicCamera|THREE.PerspectiveCamera,
    ordinary:readonly THREE.Object3D[],radius:number,clipPlanes:readonly THREE.Plane[]=[]):ExactNativeBlockHitV2|undefined {
  if(!Number.isFinite(radius)||radius<0)return;
  const worldVisible=(h:THREE.Intersection)=>{
    const point=h.object instanceof THREE.Points&&h.index!==undefined?new THREE.Vector3().fromBufferAttribute(h.object.geometry.getAttribute("position"),h.index).applyMatrix4(h.object.matrixWorld):h.point;
    return onCamera(camera,point)&&clipPlanes.every(p=>p.distanceToPoint(point)>=-1e-9);
  };
  const registered=registeredObjects.filter(visible);
  const blockers=[...occluders,...ordinary].filter(visible);
  if(!registered.length)return;
  const prior=ray.params.Line.threshold,priorPoint=ray.params.Points.threshold;ray.params.Points.threshold=radius;
  ray.params.Line.threshold=radius;
  try{
    const hits=ray.intersectObjects(registered,false).filter(worldVisible);
    const hit=hits[0];
    if(!hit)return;
    const leaf=resolve(hit);if(!leaf)return;
    const sameLeaf=(h:THREE.Intersection)=>{
      const sibling=resolve(h);
      return sibling?.instanceId===leaf.instanceId&&sibling.objectId===leaf.objectId;
    };
    const epsilon=Math.max(1e-6,hit.distance*1e-7);
    const occluded=(r:THREE.Raycaster,distance:number)=>r.intersectObjects(blockers,false)
      .some(h=>h.distance<=distance+epsilon&&!sameLeaf(h)&&worldVisible(h));
    if(occluded(ray,hit.distance))return;
    if(leaf.locked||hits.slice(1).some(h=>h.distance<=hit.distance+epsilon&&!sameLeaf(h)))return claim;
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
function drawingMarquee(leaves:ReadonlyMap<THREE.Object3D,BlockLeaf>,buckets:Iterable<NativeOccurrenceBucketV2>,
    metadata:ReadonlyMap<string,BlockLeaf>,eligibleCounts:ReadonlyMap<string,number>,rootOrder:ReadonlyMap<string,number>,area:MarqueeState,
    camera:THREE.Camera,pane:PaneRect):string[]{
  const rect=marqueeRectFromState(area),test=meshMarqueeTest(camera,pane,rect);
  const result=new Map<string,number>();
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
    if(hit)result.set(leaf.instanceId,(result.get(leaf.instanceId)??0)+1);
  }
  const projection=marqueeProjection(camera,pane,rect);
  if(projection)for(const bucket of buckets){
    if(!visible(bucket.mesh))continue;
    const frustum=new THREE.Frustum().setFromProjectionMatrix(projection.clone().multiply(bucket.mesh.matrixWorld));
    for(const row of bucket.marquee(frustum,(object,r)=>{
      const leaf=metadata.get(occurrenceKey(r));
      return !!leaf&&!leaf.locked&&test({id:r.instanceId,object,box:bucket.geometry.boundingBox!});
    }))result.set(row.instanceId,(result.get(row.instanceId)??0)+1);
  }
  return [...result].filter(([id,hits])=>!rect.windowSelect||hits===eligibleCounts.get(id))
    .map(([id])=>id).sort((a,b)=>(rootOrder.get(a)??0)-(rootOrder.get(b)??0));
}
const defaultColor:RGBA=[187,199,218,0],leafBudget=32768,stepBudget=262144;
const axis=(v:{x:number;y:number;z:number})=>new THREE.Vector3(v.x,v.y,v.z);
function placement(p:KernelDisplayPlacementV2){
  return new THREE.Matrix4().makeBasis(axis(p.x_axis),axis(p.y_axis),axis(p.normal)).setPosition(axis(p.origin));
}
function position(rows:KernelRenderCacheV2["positions"]){
  return new THREE.Float32BufferAttribute(rows.flatMap(p=>[...p]),3);
}

/** Only Three caches. The already validated Rust graph remains the owner of
 * each reference; a definition is not inserted into the root pick registry. */
export function nativeDocumentDisplayV2(graph:DisplayGraphV2,surface:THREE.MeshStandardMaterial,wire:THREE.LineBasicMaterial,initialMode:DisplayMode="shaded",visibility?:import("../scenes/model").Visibility,batchInstances=true){
  const root=new THREE.Group(),occluders:THREE.Mesh[]=[];
  const leaves=new Map<THREE.Object3D,BlockLeaf>();
  const variants=new Map<THREE.Material,Map<string,THREE.Material>>();
  let selectedInstances:ReadonlySet<string>=new Set();
  let isolatedInstances:ReadonlySet<string>|undefined;
  root.name="Exact native block instances";
  const selectedDraw=new NativeSelectedOccurrenceDrawV2(root);
  let layers=new Map<string,Layer>(),materials=new Map<string,Material>();
  let defs=new Map<string,DisplayGraphV2["definitions"][number]>(),objects=new Map<string,DisplayGraphV2["objects"][number]>();
  let instances=new Map<string,DisplayGraphV2["instances"][number]>(),views=new Map<string,DisplayGraphV2["definitionViews"][number]["cache"]>();
  let owners=new Map<string,DisplayGraphV2["objects"][number]>();
  const painted=new Map<string,Map<string,Material>>();
  const usedGeometry=new Set<THREE.BufferGeometry>(),usedMaterial=new Set<THREE.Material>();
  const roles=new Map<THREE.Material,{kind:ExactPresentationRole;opacity:number}>();
  let mode=initialMode,planes:THREE.Plane[]=[];
  const surfaces=new Map<string,THREE.MeshStandardMaterial>(),wires=new Map<string,THREE.LineBasicMaterial>(),points=new Map<string,THREE.PointsMaterial>();
  type Asset={cache:DisplayGraphV2["definitionViews"][number]["cache"];fill?:THREE.BufferGeometry;lines:THREE.BufferGeometry;placement:THREE.Matrix4;chain:boolean;point?:boolean};
  const reusable=new Map<string,Asset>(),retired=new Set<Asset>();
  const buckets=new Map<string,NativeOccurrenceBucketV2>(),bucketByMesh=new Map<THREE.Object3D,NativeOccurrenceBucketV2>();
  type Fallback={object:THREE.Group;pick:THREE.Object3D;asset:Asset;surface?:THREE.MeshStandardMaterial;wire:THREE.Material};
  const fallback=new Map<string,Fallback>(),fallbackRoots=new Map<string,THREE.Group>(),metadata=new Map<string,BlockLeaf>(),eligibleCounts=new Map<string,number>(),rootOrder=new Map<string,number>();
  let complete=true,appearanceSignature="";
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
    const {color:[r,g,b],transparency}=s,key=JSON.stringify([r,g,b,transparency,curve,s.finish]);
    const color=new THREE.Color().setRGB(r/255,g/255,b/255,THREE.SRGBColorSpace);
    if(fill){
      let mat=surfaces.get(key);if(mat)return mat;
      mat=surface.clone();mat.color=color;delete mat.userData.exactBaseColorHex;
      if(s.finish){
        mat.metalness=THREE.MathUtils.clamp(s.finish.reflectivity??0,0,1);
        mat.roughness=THREE.MathUtils.clamp(1-(s.finish.reflection_glossiness??.25),.04,1);
        mat.userData.authoredFinish=true;
        applyEmission(mat,s.finish);
        const tile=textureById(s.finish.render_material_id);
        if(tile)mapSurface(mat,tile);
      }
      roles.set(mat,{kind:"surface",opacity:1-transparency});
      styleExactPresentation(mat,mode,"surface",1-transparency);
      mat.clippingPlanes=planes;surfaces.set(key,mat);usedMaterial.add(mat);return mat;
    }
    let mat=wires.get(key);if(mat)return mat;
    // Default layer strokes must contrast with their own shaded fill.
    // Keep authored finishes and explicit layer colours intact.
    const neutral=!s.finish&&((r===184&&g===196&&b===215)||(r===187&&g===199&&b===218));
    mat=wire.clone();mat.color=neutral?new THREE.Color(curve?0x006e85:0x283a50):color;delete mat.userData.exactBaseColorHex;
    roles.set(mat,{kind:curve?"curve":"edge",opacity:1-transparency});
    styleExactPresentation(mat,mode,curve?"curve":"edge",1-transparency);
    mat.clippingPlanes=planes;wires.set(key,mat);usedMaterial.add(mat);return mat;
  }
  function asset(id:string){
    const v=views.get(id);if(!v)return;
    const prior=reusable.get(id);
    if(prior&&(prior.cache===v||JSON.stringify(prior.cache)===JSON.stringify(v))){prior.cache=v;return prior;}
    if(prior)retired.add(prior);
    if("point" in v){
      const lines=new THREE.BufferGeometry().setAttribute("position",position([[0,0,0]]));
      usedGeometry.add(lines);
      const found={cache:v,lines,placement:new THREE.Matrix4().makeTranslation(v.point.x,v.point.y,v.point.z),chain:false,point:true,fill:undefined};
      reusable.set(id,found);return found;
    }
    const chain="entityId" in v;
    const lines=new THREE.BufferGeometry().setAttribute("position",position(chain?v.positions:v.edges));
    const fill=chain?undefined:new THREE.BufferGeometry()
      .setAttribute("position",position(v.positions)).setAttribute("normal",position(v.normals)).setIndex([...v.indices]);
    usedGeometry.add(lines);if(fill)usedGeometry.add(fill);
    const found={cache:v,fill,lines,placement:placement(v.placement),chain,point:false};reusable.set(id,found);return found;
  }
  function instanceMaterial<T extends THREE.Material>(base:T,id:string):T{
    const dim=isolatedInstances&&!isolatedInstances.has(id);
    if(!dim&&!selectedInstances.has(id))return base;
    let styles=variants.get(base);
    if(!styles){styles=new Map();variants.set(base,styles);}
    const key=dim?"dim":"selected";
    const previous=styles.get(key);
    if(previous)return previous as T;
    const mat=base.clone();
    mat.clippingPlanes=planes;
    if(dim)applyEditVeilToMaterial(mat,!(mat instanceof THREE.MeshStandardMaterial));
    else if(mat instanceof THREE.MeshStandardMaterial){
      mat.colorWrite=true;mat.color.setHex(0xffd43b);mat.emissive.setHex(0x4d3b00);mat.emissiveIntensity=.55;
    }else if("color" in mat&&mat.color instanceof THREE.Color){mat.colorWrite=true;mat.color.setHex(0xffd43b);}
    styles.set(key,mat);usedMaterial.add(mat);
    return mat;
  }
  function sameIds(a?:ReadonlySet<string>,b?:ReadonlySet<string>){
    return a===b||!!a&&!!b&&a.size===b.size&&[...a].every(id=>b.has(id));
  }
  type Desired={leaf:BlockLeaf;geo:Asset;transform:THREE.Matrix4;relative:THREE.Matrix4;surface?:THREE.MeshStandardMaterial;wire:THREE.Material};
  const snapRows:Pick<Desired,"leaf"|"transform">[]=[];
  let clippedRootVisibility:{world:THREE.Matrix4;planes:THREE.Plane[];ids:Set<string>}|undefined;
  let lodPairs:NativeLodPairV2[]=[];
  function refresh(next:DisplayGraphV2,nextVisibility?:import("../scenes/model").Visibility){
    selectedDraw.reset();
    let appearanceChanged=false;
    if(!appearanceSignature||next!==graph){
      const signature=JSON.stringify([next.materials,next.layers.map(r=>[r.id,r.color,r.material]),
        next.objects.map(r=>[r.id,r.layer,r.material,r.material_source]),
        next.instances.map(r=>[r.id,r.layer,r.material,r.material_source])]);
      appearanceChanged=signature!==appearanceSignature;appearanceSignature=signature;
    }
    graph=next;visibility=nextVisibility;
    layers=new Map(graph.layers.map(x=>[x.id,x]));materials=new Map(graph.materials.map(x=>[x.id,x]));
    defs=new Map(graph.definitions.map(x=>[x.id,x]));objects=new Map(graph.objects.map(x=>[x.id,x]));
    instances=new Map(graph.instances.map(x=>[x.id,x]));views=new Map(graph.definitionViews.map(x=>[x.objectId,x.cache]));
    owners=new Map(graph.objects.filter(x=>x.owner.kind==="model").map(x=>[x.entityId,x]));
    painted.clear();for(const m of graph.materials)for(const [object,face] of m.face_bindings??[]){
      const overrides=painted.get(object)??new Map<string,Material>();overrides.set(face,m);painted.set(object,overrides);
    }
    for(const [id,asset] of reusable)if(!views.has(id)){retired.add(asset);reusable.delete(id);}
    let count=0,steps=0;complete=true;
    const desired:Desired[]=[],rootTransforms=new Map<string,THREE.Matrix4>();
    rootOrder.clear();
    function instance(item:DisplayGraphV2["instances"][number],parentTransform:THREE.Matrix4,parentRelative:THREE.Matrix4,path:string[],parent?:Style){
      if(++steps>stepBudget||path.length>=64||path.includes(item.id)){complete=false;return;}
      const inherited=style(item,parent);if(inherited.hidden)return;
      const def=defs.get(item.definition);if(!def){complete=false;return;}
      const t=item.metre_transform,local=new THREE.Matrix4().set(
        t[0][0],t[0][1],t[0][2],t[0][3],t[1][0],t[1][1],t[1][2],t[1][3],
        t[2][0],t[2][1],t[2][2],t[2][3],0,0,0,1);
      const transform=parentTransform.clone().multiply(local),relative=path.length?parentRelative.clone().multiply(local):new THREE.Matrix4();
      const nextPath=[...path,item.id];
      if(!path.length)rootTransforms.set(item.id,transform);
      for(const id of def.members){
        if(!complete)return;
        const child=instances.get(id);if(child){instance(child,transform,relative,nextPath,inherited);continue;}
        if(++count>leafBudget||++steps>stepBudget){complete=false;return;}
        const member=objects.get(id);if(!member){complete=false;return;}
        const appearance=style(member,inherited);if(appearance.hidden)continue;
        const geo=asset(id);if(!geo){complete=false;return;}
        const leaf={instanceId:nextPath[0],instancePath:nextPath,objectId:id,locked:appearance.locked};
        let materialWire:THREE.Material=material(appearance,false,geo.chain||geo.point);
        if(geo.point){
          const base=materialWire as THREE.LineBasicMaterial;
          let mat=points.get(base.uuid);
          if(!mat){mat=new THREE.PointsMaterial({color:base.color,size:6,sizeAttenuation:false});points.set(base.uuid,mat);usedMaterial.add(mat);}
          mat.opacity=base.opacity;mat.transparent=base.transparent;mat.clippingPlanes=planes;materialWire=mat;
        }
        desired.push({leaf,geo,transform:transform.clone().multiply(geo.placement),relative:relative.clone().multiply(geo.placement),
          surface:geo.fill?instanceMaterial(material(appearance,true) as THREE.MeshStandardMaterial,leaf.instanceId):undefined,wire:instanceMaterial(materialWire,leaf.instanceId)});
      }
    }
    for(const item of graph.instances)if(item.owner.kind==="model"){
      rootOrder.set(item.id,rootOrder.size);instance(item,new THREE.Matrix4(),new THREE.Matrix4(),[]);
      if(!complete)break;
    }
    // Never expose a partial expanded drawing as editable selection authority.
    if(!complete)desired.length=0;
    const batchRows=new Map<string,{items:Desired[];rows:NativeBucketRowV2[];anchor:THREE.Vector3}>();
    const fallbackRows=new Map<string,Desired>();
    snapRows.length=0;metadata.clear();eligibleCounts.clear();clippedRootVisibility=undefined;
    for(const row of desired){
      const id=occurrenceKey(row.leaf);metadata.set(id,row.leaf);
      snapRows.push({leaf:row.leaf,transform:row.transform});
      if(!row.leaf.locked)eligibleCounts.set(row.leaf.instanceId,(eligibleCounts.get(row.leaf.instanceId)??0)+1);
      const anchor=nativeOccurrenceTileV2(row.transform);
      if(batchInstances&&!selectedInstances.has(row.leaf.instanceId)&&!isolatedInstances?.has(row.leaf.instanceId)&&row.geo.fill&&row.surface&&row.geo.lines.getAttribute("position").count&&canBatchNativeOccurrenceV2(row.transform,row.surface,row.wire,anchor)){
        const k=[row.geo.fill.uuid,row.surface.uuid,row.wire.uuid,...anchor.toArray()].join(",");
        let group=batchRows.get(k);if(!group){group={items:[],rows:[],anchor};batchRows.set(k,group);}
        group.items.push(row);group.rows.push({...row.leaf,transform:row.transform});
      }else fallbackRows.set(id,row);
    }
    // Edge expansion is only a rendering optimization. Complex repeated
    // prototypes reuse their existing shared geometry if the actual rounded
    // expansion allocation would exhaust the scene's presentation budget.
    let availableBytes=NATIVE_OCCURRENCE_BUFFER_BUDGET_V2;
    for(const [k,group] of batchRows){
      const existing=buckets.get(k),bytes=nativeOccurrenceBufferBytesV2(group.rows.length,group.items[0].geo.lines.getAttribute("position").count,existing?.capacity);
      if((group.rows.length<4&&!existing)||bytes>availableBytes){
        for(const row of group.items)fallbackRows.set(occurrenceKey(row.leaf),row);
        batchRows.delete(k);
      }else availableBytes-=bytes;
    }
    const validAssets=new Set([...reusable.values()].map(asset=>asset.fill));
    for(const [k,bucket] of buckets)if(!batchRows.has(k)){
      if(!appearanceChanged&&validAssets.has(bucket.geometry)&&bucket.allocatedBytes<=availableBytes&&canBatchNativeOccurrenceV2(new THREE.Matrix4(),bucket.surface,bucket.wire)){
        availableBytes-=bucket.allocatedBytes;
        if(bucket.mesh.count)bucket.clear();
      }else{bucket.dispose();buckets.delete(k);}
    }
    bucketByMesh.clear();occluders.length=0;lodPairs=[];
    for(const [k,{items,rows,anchor}] of batchRows){
      let bucket=buckets.get(k);
      if(!bucket){
        const first=items[0];bucket=new NativeOccurrenceBucketV2(first.geo.fill!,first.geo.lines,first.surface!,first.wire,rows,anchor);
        buckets.set(k,bucket);root.add(bucket.root);
      }else if(bucket.mesh.count===0)bucket.refill(rows);
      else{
        const nextIds=new Set(rows.map(occurrenceKey));
        for(let slot=bucket.mesh.count-1;slot>=0;slot--){const row=bucket.identityAt(slot)!;if(!nextIds.has(occurrenceKey(row)))bucket.remove(row);}
        for(const row of rows)bucket.upsert(row);
      }
      bucketByMesh.set(bucket.mesh,bucket);occluders.push(bucket.mesh);
      const radius=nativeLodMemberRadiusV2(bucket.geometry,bucket.edgePrototype);
      lodPairs.push({surface:bucket.mesh,wire:bucket.edges,maxMemberRadius:radius*rows.reduce((scale,row)=>Math.max(scale,row.transform.getMaxScaleOnAxis()),0)});
    }
    for(const [id,old] of fallback)if(!fallbackRows.has(id)){old.object.removeFromParent();fallback.delete(id);}
    leaves.clear();
    const activeRoots=new Set<string>(),selectedRows:SelectedOccurrenceDrawRowV2[]=[];
    for(const [id,row] of fallbackRows){
      const rootId=row.leaf.instanceId,rootTransform=rootTransforms.get(rootId)!;
      let holder=fallbackRoots.get(rootId);
      if(!holder){
        holder=new THREE.Group();holder.name="Native block "+rootId;holder.matrixAutoUpdate=false;
        fallbackRoots.set(rootId,holder);root.add(holder);
      }
      holder.matrix.copy(rootTransform);holder.matrixWorldNeedsUpdate=true;activeRoots.add(rootId);
      let old=fallback.get(id);
      if(!old||old.asset!==row.geo||old.surface!==row.surface||old.wire!==row.wire){
        old?.object.removeFromParent();
        const object=new THREE.Group();object.matrixAutoUpdate=false;
        let pick:THREE.Object3D;
        if(row.geo.point){pick=new THREE.Points(row.geo.lines,row.wire as THREE.PointsMaterial);object.add(pick);}
        else{
          const line=row.geo.chain?new THREE.Line(row.geo.lines,row.wire):new THREE.LineSegments(row.geo.lines,row.wire);
          if(row.geo.fill&&row.surface){pick=new THREE.Mesh(row.geo.fill,row.surface);object.add(pick,line);}
          else{pick=line;object.add(line);}
        }
        old={object,pick,asset:row.geo,surface:row.surface,wire:row.wire};fallback.set(id,old);holder.add(object);
      }
      old.object.matrix.copy(row.relative);
      old.object.matrixWorldNeedsUpdate=true;
      leaves.set(old.pick,row.leaf);if(old.pick instanceof THREE.Mesh)occluders.push(old.pick);
      if(batchInstances&&selectedInstances.has(rootId)&&!row.leaf.locked&&!isolatedInstances&&row.geo.fill&&row.surface&&row.wire instanceof THREE.LineBasicMaterial)
        selectedRows.push({holder,object:old.object,geometry:row.geo.fill,edges:row.geo.lines,surface:row.surface,wire:row.wire,transform:row.transform,identity:id});
    }
    for(const [id,holder] of fallbackRoots)if(!activeRoots.has(id)){holder.removeFromParent();fallbackRoots.delete(id);}
    for(const geo of retired){geo.fill?.dispose();geo.lines.dispose();if(geo.fill)usedGeometry.delete(geo.fill);usedGeometry.delete(geo.lines);}
    retired.clear();root.updateWorldMatrix(true,true);
    selectedDraw.reset(selectedRows,Math.max(0,NATIVE_OCCURRENCE_BUFFER_BUDGET_V2-[...buckets.values()].reduce((n,b)=>n+b.allocatedBytes,0)));
    for(const row of fallback.values()){
      const leaf=leaves.get(row.pick),wire=row.object.children[1];
      if(leaf&&!selectedInstances.has(leaf.instanceId)&&!isolatedInstances?.has(leaf.instanceId)&&
        row.pick instanceof THREE.Mesh&&wire instanceof THREE.LineSegments)lodPairs.push({surface:row.pick,wire});
    }
  }
  // Use the displayed occurrence path, including nested placements and
  // visibility. Keep the kernel's double precision vertices and edge IDs.
  function pencilSnaps(instanceId:string){
    const caches:KernelRenderCacheV2[]=[],curveCaches:KernelCurveRenderCacheV2[]=[],pointCaches:KernelPointCacheV2[]=[];
    root.updateWorldMatrix(true,false);
    for(const {leaf,transform} of snapRows){
      if(leaf.instanceId!==instanceId)continue;
      const cache=views.get(leaf.objectId)!;
      const world=root.matrixWorld.clone().multiply(transform);
      const column=(i:number)=>new THREE.Vector3().setFromMatrixColumn(world,i);
      const placement={origin:column(3),x_axis:column(0),y_axis:column(1),normal:column(2)};
      if("point" in cache)pointCaches.push({...cache,point:placement.origin});
      else if("bodyId" in cache)caches.push({...cache,placement});
      else curveCaches.push({...cache,placement});
    }
    return {caches,curveCaches,pointCaches};
  }
  refresh(graph,visibility);
  const hitLeaf=(hit:THREE.Intersection)=>{
    const bucket=bucketByMesh.get(hit.object);
    if(bucket&&hit.instanceId!==undefined){const row=bucket.identityAt(hit.instanceId);return row&&metadata.get(occurrenceKey(row));}
    return leaves.get(hit.object);
  };
  return {root,occluders,get complete(){return complete;},sync:refresh,pencilSnaps,lodPairs:()=>lodPairs,
    renderSelected:<T>(draw:()=>T):T=>planes.length||isolatedInstances?draw():selectedDraw.draw(draw),
    instanceGroup:(id:string)=>fallbackRoots.get(id),
    instanceVisible:(id:string)=>{
      if(!eligibleCounts.has(id)||!root.visible)return false;
      if(!planes.length)return true;
      root.updateWorldMatrix(true,false);
      const world=root.matrixWorld;
      if(!clippedRootVisibility||!clippedRootVisibility.world.equals(world)||!sameNativeClipPlanesV2(clippedRootVisibility.planes,planes)){
        const ids=new Set<string>(),matrix=new THREE.Matrix4();
        for(const {leaf,transform} of snapRows){
          if(leaf.locked||ids.has(leaf.instanceId))continue;
          const geo=reusable.get(leaf.objectId);if(!geo)continue;
          matrix.multiplyMatrices(world,transform);
          if((geo.fill&&visibleNativeClipPrimitiveV2(geo.fill,matrix,planes,"triangle"))||
            visibleNativeClipPrimitiveV2(geo.lines,matrix,planes,geo.point?"point":geo.chain?"chain":"segment"))ids.add(leaf.instanceId);
        }
        clippedRootVisibility={world:world.clone(),planes:planes.map(p=>p.clone()),ids};
      }
      return clippedRootVisibility.ids.has(id);
    },
    instanceQuaternion:(id:string):THREE.Quaternion|undefined=>{
      const holder=fallbackRoots.get(id);
      if(holder){
        holder.updateWorldMatrix(true,false);
        const p=new THREE.Vector3(),q=new THREE.Quaternion(),s=new THREE.Vector3();
        holder.matrixWorld.decompose(p,q,s);
        return Number.isFinite(q.x)&&q.lengthSq()>1e-6?q.normalize():undefined;
      }
      const row=instances.get(id);
      if(row?.metre_transform?.length===4){
        const r=row.metre_transform;
        const m=new THREE.Matrix4().set(
          r[0][0],r[0][1],r[0][2],r[0][3],
          r[1][0],r[1][1],r[1][2],r[1][3],
          r[2][0],r[2][1],r[2][2],r[2][3],
          r[3][0],r[3][1],r[3][2],r[3][3],
        );
        const p=new THREE.Vector3(),q=new THREE.Quaternion(),s=new THREE.Vector3();
        m.decompose(p,q,s);
        return Number.isFinite(q.x)&&q.lengthSq()>1e-6?q.normalize():undefined;
      }
      return undefined;
    },
    renderSurfaces:()=>{
      const meshes:THREE.Mesh[]=[];
      const instanced:{mesh:THREE.Mesh;matrices:THREE.Matrix4[]}[]=[];
      if(!root.visible)return {meshes,instanced};
      root.updateWorldMatrix(true,true);
      for(const row of fallback.values()){
        if(row.pick instanceof THREE.Mesh&&visible(row.pick))meshes.push(row.pick);
      }
      for(const bucket of buckets.values()){
        if(!visible(bucket.mesh)||bucket.mesh.count<=0)continue;
        const matrices:THREE.Matrix4[]=[];
        const local=new THREE.Matrix4();
        for(let i=0;i<bucket.mesh.count;i++){
          bucket.mesh.getMatrixAt(i,local);
          matrices.push(bucket.mesh.matrixWorld.clone().multiply(local));
        }
        instanced.push({mesh:bucket.mesh,matrices});
      }
      return {meshes,instanced};
    },
    renderSegments:():number[]=>{
      const xyz:number[]=[];
      if(!root.visible)return xyz;
      root.updateWorldMatrix(true,true);
      const pt=new THREE.Vector3();
      const pushSegs=(obj:THREE.Object3D,pos:THREE.BufferAttribute|THREE.InterleavedBufferAttribute,count:number,chain:boolean)=>{
        const step=chain?1:2;
        if(chain){
          for(let i=1;i<count;i++){
            pt.fromBufferAttribute(pos,i-1).applyMatrix4(obj.matrixWorld);xyz.push(pt.x,pt.y,pt.z);
            pt.fromBufferAttribute(pos,i).applyMatrix4(obj.matrixWorld);xyz.push(pt.x,pt.y,pt.z);
          }
        }else{
          for(let i=0;i+1<count;i+=step){
            pt.fromBufferAttribute(pos,i).applyMatrix4(obj.matrixWorld);xyz.push(pt.x,pt.y,pt.z);
            pt.fromBufferAttribute(pos,i+1).applyMatrix4(obj.matrixWorld);xyz.push(pt.x,pt.y,pt.z);
          }
        }
      };
      for(const row of fallback.values()){
        if(!visible(row.object))continue;
        for(const child of row.object.children){
          if(child instanceof THREE.LineSegments){
            const pos=child.geometry.getAttribute("position");
            if(pos)pushSegs(child,pos,pos.count,false);
          }else if(child instanceof THREE.Line){
            const pos=child.geometry.getAttribute("position");
            if(pos)pushSegs(child,pos,pos.count,true);
          }
        }
      }
      for(const bucket of buckets.values()){
        if(!visible(bucket.edges)||bucket.mesh.count<=0)continue;
        const pos=bucket.edges.geometry.getAttribute("position");
        const count=bucket.edges.geometry.drawRange.count;
        if(pos&&count>0)pushSegs(bucket.edges,pos,Math.min(pos.count,count),false);
      }
      return xyz;
    },
    instanceBounds:(id:string)=>{
      const holder=fallbackRoots.get(id);if(!holder)return null;
      holder.updateWorldMatrix(true,true);
      const box=new THREE.Box3().setFromObject(holder);
      return box.isEmpty()?null:box;
    },
    setSelectedInstances:(ids:ReadonlySet<string>)=>{
      if(sameIds(ids,selectedInstances))return;
      selectedInstances=ids;refresh(graph,visibility);
    },
    setIsolation:(ids?:ReadonlySet<string>)=>{
      if(sameIds(ids,isolatedInstances))return;
      isolatedInstances=ids;refresh(graph,visibility);
    },
    drawingMarquee:(area:MarqueeState,camera:THREE.Camera,pane:PaneRect)=>drawingMarquee(leaves,buckets.values(),metadata,eligibleCounts,rootOrder,area,camera,pane),
    pickInstance:(ray:THREE.Raycaster,camera:THREE.OrthographicCamera|THREE.PerspectiveCamera,
      ordinary:readonly THREE.Object3D[],radius:number,wholeRoot=false)=>pickNativeBlockLeaf([...leaves.keys(),...bucketByMesh.keys()],hitLeaf,occluders,ray,camera,ordinary,radius,wholeRoot?planes:[]),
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
    /** Ordinary resident materials are passed after KernelReadDisplay has
     * rebound the authoritative rows. Retire only truly unused styles. */
    pruneMaterials:(ordinary:readonly THREE.Material[])=>{
      const active=new Set(ordinary);
      for(const row of fallback.values()){if(row.surface)active.add(row.surface);active.add(row.wire);}
      for(const bucket of buckets.values()){active.add(bucket.surface);active.add(bucket.wire);}
      const pointBase=new Set<string>();
      for(const [key,mat] of points)if(active.has(mat))pointBase.add(key);
      for(const mat of wires.values())if(pointBase.has(mat.uuid))active.add(mat);
      for(const [key,mat] of points)if(!active.has(mat))points.delete(key);
      for(const [key,mat] of surfaces)if(!active.has(mat))surfaces.delete(key);
      for(const [key,mat] of wires)if(!active.has(mat))wires.delete(key);
      for(const mat of usedMaterial)if(!active.has(mat)){mat.dispose();usedMaterial.delete(mat);roles.delete(mat);}
    },
    setMode:(next:DisplayMode)=>{
      if(mode===next)return;mode=next;
      for(const styles of variants.values())for(const mat of styles.values()){usedMaterial.delete(mat);mat.dispose();}
      variants.clear();
      for(const [mat,{kind,opacity}] of roles){
        if(mat instanceof THREE.MeshStandardMaterial&&!mat.userData.authoredFinish)mat.roughness=next==="rendered"?.42:.75;
        styleExactPresentation(mat,mode,kind,opacity);
      }
      refresh(graph,visibility);
    },
    setClipping:(next:THREE.Plane[])=>{planes=next;for(const mat of usedMaterial){mat.clippingPlanes=planes;mat.needsUpdate=true;}},
    dispose:()=>{selectedDraw.reset();root.removeFromParent();leaves.clear();fallbackRoots.clear();for(const bucket of buckets.values())bucket.dispose();buckets.clear();for(const g of usedGeometry)g.dispose();for(const m of usedMaterial)m.dispose();},
  };
}
