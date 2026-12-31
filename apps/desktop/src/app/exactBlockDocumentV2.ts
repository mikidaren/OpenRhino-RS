import {polarMatrix} from "../rhino/polarAxis";
import {cplaneZAxis,type CPlanePt,type CPlaneState} from "../viewport/cplane";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

export type ExactBlockGraphV2=Extract<KernelReadProjectionV2["documentGraph"],{status:"ready"}>;
type Definition=ExactBlockGraphV2["definitions"][number];
type Occurrence=ExactBlockGraphV2["instances"][number];
export type ExactBlockEditV2={kind:"block";edit:
  | {operation:"define_with_initial_instance"|"define_at_base_with_initial_instance";definition:Definition;model_objects:readonly string[];instance:Occurrence}
  | {operation:"insert";instance:Occurrence}
  | {operation:"edit_geometry";definition:string;object:string;replacement:{kind:"line";id:string;start:CPlanePt;end:CPlanePt}}
};
export type ExactBlockPlanV2={edit:ExactBlockEditV2}|{error:string};
const fold=(s:string)=>s.trim().toLowerCase();
export function findExactBlockDefinitionV2(graph:ExactBlockGraphV2|undefined,name:string):Definition|undefined {
  const rows=graph?.definitions.filter(d=>fold(d.name)===fold(name));
  if(rows?.length===1)return rows[0];
}
export function exactBlockNameV2(value:string){
  const name=value.trim();
  return name.length>0&&name.length<=128&&!/[\x00-\x1f\x7f-\x9f]/.test(name)?name:undefined;
}
export function exactBlockLayerV2(graph:ExactBlockGraphV2,activeLayer:string){
  const matches=graph.layers.filter(l=>fold(l.name)===fold(activeLayer));
  if(matches.length!==1)return;
  for(let row:typeof matches[number]|undefined=matches[0],depth=0;row;depth++){
    if(!row.visible||row.locked||depth>=64)return;
    if(row.parent===null)return matches[0];
    const parent:string=row.parent;
    row=graph.layers.find(l=>l.id===parent);
  }
}
export function planExactBlockDefinitionV2(graph:ExactBlockGraphV2,objectIds:readonly string[],id:string,
  instanceId:string,name:string,layerName:string,base:CPlanePt):ExactBlockPlanV2 {
  const translation=base.map(x=>x/graph.metresPerUnit), metre=translation.map(x=>x*graph.metresPerUnit);
  if(!translation.every(Number.isFinite)||!metre.every((x,i)=>Number.isFinite(x)&&Math.abs(x-base[i]!)<=1e-9))
    return {error:"That block base point cannot be represented in the native document units."};
  const layer=exactBlockLayerV2(graph,layerName);
  if(!layer)return {error:"The current layer is hidden, locked, or missing in the exact document."};
  if(!objectIds.length||new Set(objectIds).size!==objectIds.length)return {error:"Select eligible exact model objects first."};
  if(graph.definitions.some(d=>fold(d.name)===fold(name)))return {error:"That block name is already in use."};
  const moved=new Set(objectIds);
  const groupMap=new Map(graph.groups.map(g=>[g.id,g]));
  const leavesOf=(groupId:string)=>{
    const out=new Set<string>(),visited=new Set<string>(),stack=[groupId];
    while(stack.length){
      const cur=stack.pop()!;
      if(visited.has(cur))continue;
      visited.add(cur);
      const grp=groupMap.get(cur);
      if(!grp)continue;
      for(const m of grp.members){
        if(groupMap.has(m))stack.push(m);
        else out.add(m);
      }
    }
    return out;
  };
  for(const g of graph.groups){
    const leaves=leavesOf(g.id);
    if(!leaves.size)continue;
    let overlap=0;
    for(const id of leaves)if(moved.has(id))overlap++;
    if(overlap===0||overlap===leaves.size)continue;
    if([...moved].every(id=>leaves.has(id)))continue;
    return {error:"Select whole groups, or a subset inside one group, before defining a block."};
  }
  // Native rebases selected members at the clicked datum and places the first
  // occurrence together; the legacy zero-datum wire remains unchanged.
  const matrix=(p:number[])=>[[1,0,0,p[0]||0],[0,1,0,p[1]||0],[0,0,1,p[2]||0],[0,0,0,1]] as const;
  const operation=metre.some(v=>v!==0)?"define_at_base_with_initial_instance":"define_with_initial_instance";
  return {edit:{kind:"block",edit:{operation,model_objects:objectIds,definition:{
    id,name,members:objectIds,units:graph.unitSystem,metres_per_unit:graph.metresPerUnit,custom_unit_name:"",
    description:"",url:"",url_tag:"",
  },instance:{id:instanceId,name,definition:id,owner:{kind:"model"},mode:"normal",layer:layer.id,
    material:null,material_source:"layer",native_transform:matrix(translation),metre_transform:matrix(metre)}}}};
}
function blockRotation(plane:CPlaneState,angle:number){
  const normal=cplaneZAxis(plane);
  const cardinal=normal.filter(x=>x!==0).length===1&&normal.some(x=>Math.abs(x)===1);
  const linear=polarMatrix(normal,angle%360);
  return cardinal&&angle%90===0?linear.map(x=>Math.round(x)||0):linear;
}
export function planExactBlockInsertV2(graph:ExactBlockGraphV2,definition:Definition,layerName:string,id:string,
  point:CPlanePt,scale:number,angle:number,plane:CPlaneState):ExactBlockPlanV2{
  const layer=exactBlockLayerV2(graph,layerName);
  if(!layer)return {error:"The current layer is hidden, locked, or missing in the exact document."};
  if(!graph.definitions.some(d=>d.id===definition.id))return {error:"That definition no longer exists."};
  if(!(scale>0&&Number.isFinite(scale)&&Number.isFinite(angle)&&point.every(Number.isFinite)))
    return {error:"Use a finite insertion point, positive scale, and finite rotation."};
  const r=blockRotation(plane,angle);
  const row=(i:number,x:number)=>[r[3*i]!*scale,r[3*i+1]!*scale,r[3*i+2]!*scale,x||0] as const;
  const metres=graph.metresPerUnit;
  const translation=point.map(x=>x/metres);
  const metre=translation.map(x=>x*metres);
  if(!translation.every(Number.isFinite)||!metre.every((x,i)=>x===point[i]))
    return {error:"That insertion point cannot be represented in the native document units."};
  const last=[0,0,0,1] as const;
  return {edit:{kind:"block",edit:{operation:"insert",instance:{id,name:definition.name,definition:definition.id,
    layer:layer.id,owner:{kind:"model"},mode:"normal",material:null,material_source:"layer",
    native_transform:[row(0,translation[0]!),row(1,translation[1]!),row(2,translation[2]!),last],
    metre_transform:[row(0,metre[0]!),row(1,metre[1]!),row(2,metre[2]!),last],
  }}}};
}

export type ExactBlockLineV2=Readonly<{objectId:string;entityId:string}>;
export function exactBlockLinesV2(graph:ExactBlockGraphV2,definition:Definition):ExactBlockLineV2[]{
  const lines=new Map(graph.definitionViews.filter(v=>"representation" in v.cache&&v.cache.representation==="line")
    .map(v=>[v.objectId,v.cache]));
  return definition.members.flatMap(id=>{
    const row=graph.objects.find(r=>r.id===id), cache=lines.get(id);
    if(row?.owner.kind==="definition"&&row.owner.id===definition.id&&cache&&"entityId" in cache&&row.entityId===cache.entityId)
      return [{objectId:id,entityId:row.entityId}];
    return [];
  });
}

// Check the requested world point against an exact dyadic affine evaluation.
const bitsOfDouble=new DataView(new ArrayBuffer(8));
function binary64(x:number):readonly [bigint,number]{
  bitsOfDouble.setFloat64(0,x);
  const bits=bitsOfDouble.getBigUint64(0), exponent=Number((bits>>52n)&0x7ffn);
  const mantissa=(bits&0xfffffffffffffn)+(exponent?0x10000000000000n:0n);
  return [(bits>>63n)?-mantissa:mantissa,Math.max(exponent,1)-1075];
}
function affineRoundTrip(local:number,coefficient:number,offset:number,world:number){
  const [a,ae]=binary64(local),[b,be]=binary64(coefficient),[c,ce]=binary64(offset),[d,de]=binary64(world);
  const pe=ae+be,e=Math.min(pe,ce,de);
  return ((a*b)<<BigInt(pe-e))+(c<<BigInt(ce-e))===(d<<BigInt(de-e));
}

/** Never infer authored 3D geometry from a tessellation or run an arbitrary
 * inexact inverse. For an axis-aligned selected occurrence, each explicitly
 * entered point must make an exact round trip to the model coordinates. */
export function blockModelToDefinitionV2(point:CPlanePt,occurrence?:Occurrence):CPlanePt|undefined{
  if(!point.every(Number.isFinite))return;
  if(!occurrence)return point;
  const result:CPlanePt=[0,0,0],seen=new Set<number>();
  for(let i=0;i<3;i++){
    const row=occurrence.metre_transform[i]!;
    const axes=[0,1,2].filter(j=>row[j]!==0);
    const j=axes[0]!;
    if(axes.length!==1||seen.has(j))return;
    const x=(point[i]!-row[3])/row[j]!;
    if(!Number.isFinite(x)||!affineRoundTrip(x,row[j]!,row[3],point[i]!))return;
    result[j]=x||0; seen.add(j);
  }
  return result;
}
