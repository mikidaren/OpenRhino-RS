type Row=Record<string,unknown>;
type RGBA=readonly [number,number,number,number];
type Matrix=readonly [RGBA,RGBA,RGBA,RGBA];
type Mode="normal"|"hidden"|"locked"|"definition_member";
type Owner=Readonly<{kind:"model"}|{kind:"definition";id:string}>;
type Named=Readonly<{id:string;name:string}>;
type Metadata=Named&Readonly<{owner:Owner;mode:Mode;layer:string;material:string|null;material_source:"layer"|"object"|"parent"}>;
type Layer=Named&Readonly<{parent:string|null;material:string|null;color:RGBA;plot_color:RGBA;plot_weight_mm:number;visible:boolean;locked:boolean;expanded:boolean}>;
type Material=Named&Readonly<{
  face_bindings?:readonly (readonly [string,string])[];
  plugin_id:string|null;render_material_id:string|null;ambient:RGBA;diffuse:RGBA;emission:RGBA;specular:RGBA;reflection:RGBA;transparent:RGBA;
  ior:number;reflectivity:number;shine:number;transparency:number;reflection_glossiness:number;refraction_glossiness:number;fresnel_ior:number;
  shareable:boolean;disable_lighting:boolean;fresnel:boolean;use_texture_alpha:boolean;
}>;
type Group=Named&Readonly<{members:readonly string[]}>;
type Definition=Group&Readonly<{description:string;url:string;url_tag:string;units:number;metres_per_unit:number;custom_unit_name:string}>;
type ObjectRow=Metadata&Readonly<{entityId:string}>;
type Instance=Metadata&Readonly<{definition:string;native_transform:Matrix;metre_transform:Matrix}>;
type DefinitionView=Readonly<{objectId:string;definitionId:string;view:unknown}>;
export type IfcAssignment=Readonly<{id:string;class:string|null;predefined:string|null;storey:string|null}>;
export type KernelDocumentGraphDisplayV2 =
  | Readonly<{status:"unavailable";code:string}>
  | Readonly<{status:"ready";ifc?:readonly IfcAssignment[];unitSystem:number;metresPerUnit:number;sourceOmissions:readonly Readonly<{type_code:number;byte_length:number}>[];
      layers:readonly Layer[];materials:readonly Material[];groups:readonly Group[];definitions:readonly Definition[];
      objects:readonly ObjectRow[];instances:readonly Instance[];definitionViews:readonly DefinitionView[]}>;

// Match the native session_v2_document_graph display receipt budgets.
const INVALID="invalidDocumentGraphProjection", ROW_LIMIT=32768, LINK_LIMIT=131072, SOURCE_OMISSION_LIMIT=4096, VIEW_LIMIT=4096;
const rec=(x:unknown):x is Row=>x!==null&&typeof x==="object"&&!Array.isArray(x);
const check=(b:unknown):void=>{if(!b)throw Error(INVALID);};
const frozen=Object.freeze;
function row(x:unknown):Row {if(!rec(x))throw Error(INVALID);return x;}
function text(x:unknown):string {if(typeof x!=="string")throw Error(INVALID);return x;}
function id(x:unknown):string {const s=text(x);check(s.trim()!==""&&!/[\x00-\x1f\x7f-\x9f]/.test(s));return s;}
const nullable=(x:unknown)=>x===null?null:id(x);
function num(x:unknown):number {if(typeof x!=="number"||!Number.isFinite(x))throw Error(INVALID);return x;}
function uint(x:unknown,max=Number.MAX_SAFE_INTEGER):number {const n=num(x);check(Number.isSafeInteger(n)&&n>=0&&n<=max);return n;}
function bool(x:unknown):boolean {if(typeof x!=="boolean")throw Error(INVALID);return x;}
function list<T>(x:unknown,fn:(a:unknown)=>T,max=ROW_LIMIT):readonly T[] {
  if(!Array.isArray(x)||x.length>max)throw Error(INVALID);return frozen(x.map(fn));
}
function quad(x:unknown,fn:(a:unknown)=>number):RGBA {
  if(!Array.isArray(x)||x.length!==4)throw Error(INVALID);
  return frozen([fn(x[0]),fn(x[1]),fn(x[2]),fn(x[3])]);
}
const color=(x:unknown)=>quad(x,v=>uint(v,255));
function matrix(x:unknown):Matrix {
  if(!Array.isArray(x)||x.length!==4)throw Error(INVALID);
  const a=quad(x[0],num),b=quad(x[1],num),c=quad(x[2],num),d=quad(x[3],num);
  check(d[0]===0&&d[1]===0&&d[2]===0&&d[3]===1);
  return frozen([a,b,c,d]);
}
const named=(x:Row):Named=>({id:id(x.id),name:text(x.name)});
const members=(x:Row)=>list(x.members,id,LINK_LIMIT);
function metadata(x:Row):Metadata {
  const o=row(x.owner);
  const owner:Owner=o.kind==="model"&&Object.keys(o).length===1?frozen({kind:"model"}):
    o.kind==="definition"&&Object.keys(o).length===2?frozen({kind:"definition",id:id(o.id)}):(()=>{throw Error(INVALID);})();
  const m=x.mode, source=x.material_source;
  if(m!=="normal"&&m!=="hidden"&&m!=="locked"&&m!=="definition_member")throw Error(INVALID);
  if(source!=="layer"&&source!=="object"&&source!=="parent")throw Error(INVALID);
  check((owner.kind==="definition")===(m==="definition_member"));
  return {...named(x),owner,mode:m,layer:id(x.layer),material:nullable(x.material),material_source:source};
}
function index<T extends {id:string}>(items:readonly T[]):Map<string,T>{
  const map=new Map(items.map(x=>[x.id,x] as const));check(map.size===items.length);return map;
}
function ensureAcyclic(nodes:readonly string[], edges:(id:string)=>readonly string[]):void {
  const done=new Set<string>(),working=new Set<string>();
  function visit(i:string,d:number) {
    if(done.has(i))return;
    check(d<=64&&!working.has(i));working.add(i);
    for(const j of edges(i))visit(j,d+1);
    working.delete(i);done.add(i);
  }
  for(const i of nodes)visit(i,0);
}

/** Read-only display metadata. All document rows and transforms are copied
 * and frozen. Definition views are intentionally opaque to this validator;
 * use the existing exact projector, never the top-level pick authority. */
export function readKernelDocumentGraphV2(input:unknown):KernelDocumentGraphDisplayV2|undefined {
  if(input===undefined)return;
  try{
    const g=row(input);
    if(g.status==="unavailable")return frozen({status:"unavailable",code:id(g.code)});
    check(g.status==="ready");
    const unitSystem=uint(g.unitSystem,0xffffffff),metresPerUnit=num(g.metresPerUnit);
    check(metresPerUnit>0);
    const sourceOmissions=list(g.sourceOmissions,v=>{const x=row(v);return frozen({type_code:uint(x.type_code,0xffffffff),byte_length:uint(x.byte_length)});},SOURCE_OMISSION_LIMIT);
    const layers=list(g.layers,v=>{const x=row(v);return frozen({...named(x),parent:nullable(x.parent),material:nullable(x.material),
      color:color(x.color),plot_color:color(x.plot_color),plot_weight_mm:num(x.plot_weight_mm),visible:bool(x.visible),locked:bool(x.locked),expanded:bool(x.expanded)});});
    const materials=list(g.materials,v=>{const x=row(v);return frozen({...named(x),
      ...(x.face_bindings?{face_bindings:list(x.face_bindings,p=>{
        if(!Array.isArray(p)||p.length!==2)throw Error(INVALID);
        return frozen([id(p[0]),id(p[1])] as const);
      },131072)}:{}),plugin_id:nullable(x.plugin_id),render_material_id:nullable(x.render_material_id),
      ambient:color(x.ambient),diffuse:color(x.diffuse),emission:color(x.emission),specular:color(x.specular),reflection:color(x.reflection),transparent:color(x.transparent),
      ior:num(x.ior),reflectivity:num(x.reflectivity),shine:num(x.shine),transparency:num(x.transparency),reflection_glossiness:num(x.reflection_glossiness),
      refraction_glossiness:num(x.refraction_glossiness),fresnel_ior:num(x.fresnel_ior),shareable:bool(x.shareable),disable_lighting:bool(x.disable_lighting),
      fresnel:bool(x.fresnel),use_texture_alpha:bool(x.use_texture_alpha)});});
    const groups=list(g.groups,v=>{const x=row(v);return frozen({...named(x),members:members(x)});});
    const definitions=list(g.definitions,v=>{const x=row(v);return frozen({...named(x),members:members(x),description:text(x.description),url:text(x.url),url_tag:text(x.url_tag),
      units:uint(x.units,0xffffffff),metres_per_unit:num(x.metres_per_unit),custom_unit_name:text(x.custom_unit_name)});});
    const objects=list(g.objects,v=>{const x=row(v);return frozen({...metadata(x),entityId:id(x.entityId)});});
    const instances=list(g.instances,v=>{const x=row(v);return frozen({...metadata(x),definition:id(x.definition),
      native_transform:matrix(x.native_transform),metre_transform:matrix(x.metre_transform)});});
    const definitionViews=list(g.definitionViews,v=>{const x=row(v);return frozen({objectId:id(x.objectId),definitionId:id(x.definitionId),view:row(x.view)});},VIEW_LIMIT);
    check([layers,materials,groups,definitions,objects,instances].reduce((n,a)=>n+a.length,0)<=ROW_LIMIT);
    check([...groups,...definitions].reduce((n,x)=>n+x.members.length,0)<=LINK_LIMIT);
    const layerIndex=index(layers),materialIndex=index(materials),definitionIndex=index(definitions),objectIndex=index(objects),instanceIndex=index(instances);
    const groupIndex=index(groups), all=index([...objects,...instances]);
    index([...layers,...materials,...groups,...definitions,...objects,...instances]);
    const ownerOf=new Map<string,string>();
    for(const x of definitions)for(const m of x.members){check(!ownerOf.has(m));ownerOf.set(m,x.id);}
    for(const x of layers)check((x.parent===null||layerIndex.has(x.parent))&&(x.material===null||materialIndex.has(x.material)));
    for(const x of all.values())check(layerIndex.has(x.layer)&&(x.material===null||materialIndex.has(x.material))&&
      ownerOf.get(x.id)===(x.owner.kind==="model"?undefined:x.owner.id));
    for(const m of ownerOf.keys())check(all.has(m));
    for(const x of groups)check(new Set(x.members).size===x.members.length&&x.members.every(m=>all.has(m)||groupIndex.has(m)));
    ensureAcyclic(groups.map(x=>x.id),i=>groupIndex.get(i)!.members.filter(m=>groupIndex.has(m)));
    for(const x of instances)check(definitionIndex.has(x.definition));
    ensureAcyclic(layers.map(x=>x.id),i=>{const p=layerIndex.get(i)?.parent;return p?[p]:[];});
    ensureAcyclic(definitions.map(x=>x.id),i=>definitionIndex.get(i)!.members.flatMap(m=>{const x=instanceIndex.get(m);return x?[x.definition]:[];}));
    const views=new Set<string>();
    for(const x of definitionViews){
      const obj=objectIndex.get(x.objectId);
      check(!views.has(x.objectId)&&obj?.owner.kind==="definition"&&obj.owner.id===x.definitionId&&row(x.view).entityId===obj.entityId);
      views.add(x.objectId);
    }
    check(objects.every(x=>views.has(x.id)===(x.owner.kind==="definition")));
    const ifc=g.ifc===undefined?undefined:list(g.ifc,v=>{
      const x=row(v),key=id(x.id);
      check(objectIndex.has(key));
      return frozen({id:key,class:nullable(x.class),predefined:nullable(x.predefined),storey:nullable(x.storey)});
    },objects.length);
    if(ifc)index(ifc);
    return frozen({status:"ready",...(ifc?{ifc}:{}),unitSystem,metresPerUnit,sourceOmissions,layers,materials,groups,definitions,objects,instances,definitionViews});
  }catch{return frozen({status:"unavailable",code:INVALID});}
}


// Version 1 replaces only these fields on existing rows. Re-use the frozen
// base metadata and projected definition geometry instead of reparsing it.
type PatchGraph = Pick<Extract<KernelDocumentGraphDisplayV2,{status:"ready"}>,"metresPerUnit"|"layers"|"instances">;
function fields(x:Row,keys:readonly string[]):void {
  check(Object.keys(x).length===keys.length&&keys.every(k=>Object.prototype.hasOwnProperty.call(x,k)));
}
function affine(m:Matrix):void {
  const [a,b,c]=m;
  const triple=(u:number,v:number,w:number)=>{
    if(u===0||v===0||w===0)return 0;
    const uv=u*v,p=uv*w,normal=(n:number)=>Number.isFinite(n)&&Math.abs(n)>=2.2250738585072014e-308;
    check(normal(uv)&&normal(p));return p;
  };
  const terms=[triple(a[0],b[1],c[2]),triple(a[1],b[2],c[0]),triple(a[2],b[0],c[1]),
    -triple(a[0],b[2],c[1]),-triple(a[1],b[0],c[2]),-triple(a[2],b[1],c[0])];
  const sum=terms.reduce((s,n)=>s+n,0),magnitude=terms.reduce((s,n)=>s+Math.abs(n),0);
  check(Number.isFinite(magnitude)&&magnitude>=2.2250738585072014e-308&&Math.abs(sum)>16*Number.EPSILON*magnitude);
}
export function patchKernelDocumentGraphV2<T extends PatchGraph>(graph:T,input:unknown):T|undefined {
  try {
    const p=row(input);fields(p,["version","instances","layers"]);check(p.version===1);
    const transforms=list(p.instances,v=>{
      const x=row(v);fields(x,["id","native_transform","metre_transform"]);
      const native_transform=matrix(x.native_transform),metre_transform=matrix(x.metre_transform);
      affine(native_transform);affine(metre_transform);
      native_transform.forEach((r,i)=>r.forEach((n,j)=>{
        const expected=i<3&&j===3?n*graph.metresPerUnit:n;
        check(Number.isFinite(expected)&&!(expected===0&&n!==0)&&expected===metre_transform[i][j]);
      }));
      return {id:id(x.id),native_transform,metre_transform};
    },1024);
    const states=list(p.layers,v=>{
      const x=row(v);fields(x,["id","visible","locked"]);
      return {id:id(x.id),visible:bool(x.visible),locked:bool(x.locked)};
    },1024);
    check(transforms.length+states.length>0&&transforms.length+states.length<=1024);
    const replacements=index(transforms),layerReplacements=index(states);
    let instanceCount=0,layerCount=0;
    const instances=transforms.length?frozen(graph.instances.map(r=>{
      const v=replacements.get(r.id);if(!v)return r;
      check(r.owner.kind==="model");instanceCount++;
      return frozen({...r,native_transform:v.native_transform,metre_transform:v.metre_transform});
    })):graph.instances;
    const layers=states.length?frozen(graph.layers.map(r=>{
      const v=layerReplacements.get(r.id);if(!v)return r;layerCount++;
      return frozen({...r,visible:v.visible,locked:v.locked});
    })):graph.layers;
    check(instanceCount===transforms.length&&layerCount===states.length);
    return frozen({...graph,instances,layers});
  } catch {return undefined;}
}
