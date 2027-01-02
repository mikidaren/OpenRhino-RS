import {migrateNativePrimitivePorts} from "./nativePrimitivePortMigration";
import type {BlueprintGraph,BlueprintParameterScalar,BlueprintParameterSurface,BlueprintParameterUnit,BlueprintPublicParameter,NodeInstance,NodeSpec,PinDef} from "../../types/blueprint";

export const PARAMETER_SURFACE_SCHEMA="tomo.blueprint.parameter-surface/1" as const;
const sources=new Set(["input.float_slider","input.int_slider","input.float_literal","input.int_literal","input.bool_toggle"]);
const numeric=(v:unknown):v is number=>typeof v==="number"&&Number.isFinite(v);
const record=(v:unknown):v is Record<string,unknown>=>!!v&&typeof v==="object"&&!Array.isArray(v);
const text=(v:unknown):v is string=>typeof v==="string"&&!!v.trim();
const allowed=(r:Record<string,unknown>,keys:string[])=>Object.keys(r).every(k=>keys.includes(k));
const scalarTypes=["Float","Int","Bool","String"] as const;
const units:Record<BlueprintParameterUnit,[string,number]>={m:["length",1],mm:["length",.001],deg:["angle",Math.PI/180],rad:["angle",1],ratio:["ratio",1],percent:["ratio",.01],unitless:["unitless",1]};
const unit=(v:unknown):v is BlueprintParameterUnit=>typeof v==="string"&&Object.prototype.hasOwnProperty.call(units,v);
const targetKey=(v:BlueprintPublicParameter["target"])=>JSON.stringify([v.nodeId,v.paramKey]);
export function isScalar(value:unknown,kind:BlueprintPublicParameter["pinType"]):value is BlueprintParameterScalar {
  if(!record(value)||value.kind!==kind)return false;
  if(kind==="Float")return numeric(value.value);
  if(kind==="Int")return Number.isSafeInteger(value.value);
  return typeof value.value===(kind==="Bool"?"boolean":"string");
}
const scalarEqual=(a:BlueprintParameterScalar,b:BlueprintParameterScalar)=>a.kind===b.kind&&a.value===b.value;
const optional=(r:Record<string,unknown>)=>Object.fromEntries(Object.entries(r).filter(([,v])=>v!==null));

/** Detect the opt-in feature even if its definition is currently malformed.
 * Native Rust validates/evaluates formulas; JS must not cache stale geometry. */
export function hasAuthoredParameterFormulas(raw:unknown):boolean {
  return record(raw)&&Array.isArray(raw.parameters)&&raw.parameters.some(p=>record(p)&&p.formula!==undefined&&p.formula!==null);
}

/** Only this public UI validates its own optional metadata. Ordinary geometry remains usable. */
export function readParameterSurface(raw:unknown):{ok:true;surface:BlueprintParameterSurface}|{ok:false;error:string} {
  const fail=(error:string)=>({ok:false as const,error});
  if(!record(raw)||raw.schema!==PARAMETER_SURFACE_SCHEMA||!allowed(raw,["schema","parameters"])||!Array.isArray(raw.parameters))return fail("Invalid or unsupported parameter surface schema.");
  const parameters:BlueprintPublicParameter[]=[],aliases=new Set<string>(),targets=new Set<string>();
  for(const row of raw.parameters){
    if(!record(row)||!allowed(row,["id","key","label","group","order","scope","clusterId","target","pinType","control","storageUnit","displayUnit","min","max","step","defaultValue","options","formula"]))return fail("Invalid public parameter record.");
    const p=optional(row) as BlueprintPublicParameter;
    const problem=(message:string)=>fail(`${p.key??"Parameter"}: ${message}`);
    if(!text(p.id)||p.id.trim()!==p.id||!text(p.key)||p.key.trim()!==p.key||!text(p.label)||p.group!==undefined&&typeof p.group!=="string"||p.order!==undefined&&!Number.isSafeInteger(p.order))return problem("invalid identity, label or order.");
    if(aliases.has(p.id)||aliases.has(p.key))return problem("duplicate or ambiguous ID/key.");aliases.add(p.id);aliases.add(p.key);
    if(!record(p.target)||!allowed(p.target,["nodeId","paramKey","pinDirection"])||!text(p.target.nodeId)||!text(p.target.paramKey)||!["Input","Output"].includes(p.target.pinDirection))return problem("invalid target.");
    const key=targetKey(p.target);if(targets.has(key))return problem("target already exposed.");targets.add(key);
    if(p.scope!=="global"&&p.scope!=="cluster"||p.scope==="global"&&p.clusterId!==undefined||p.scope==="cluster"&&!text(p.clusterId))return problem("invalid scope.");
    if(!scalarTypes.includes(p.pinType))return problem("unsupported scalar type.");
    const isNumber=p.pinType==="Float"||p.pinType==="Int";
    if(p.formula!==undefined&&(!text(p.formula)||!isNumber||!["number","slider"].includes(p.control)))return problem("formula requires a nonempty numeric number/slider expression.");
    if(!(p.control==="enum"||isNumber&&["number","slider"].includes(p.control)||p.control==="toggle"&&p.pinType==="Bool"||p.control==="text"&&p.pinType==="String"))return problem("incompatible control.");
    const storage=p.storageUnit??"unitless",display=p.displayUnit??storage;
    if(!unit(storage)||!unit(display)||units[storage][0]!==units[display][0]||!isNumber&&storage!=="unitless")return problem("incompatible units.");
    const bounds=[p.min,p.max,p.step].filter(v=>v!==undefined);
    if(bounds.some(v=>!numeric(v)||p.pinType==="Int"&&!Number.isSafeInteger(v))||!isNumber&&bounds.length||p.min!==undefined&&p.max!==undefined&&p.min>p.max||p.step!==undefined&&p.step<=0)return problem("invalid recommended range.");
    if(p.defaultValue!==undefined&&!isScalar(p.defaultValue,p.pinType))return problem("invalid default value.");
    if(p.control==="enum"){
      if(!Array.isArray(p.options)||!p.options.length||p.options.some((o,i)=>!record(o)||!allowed(o,["label","value"])||!text(o.label)||!isScalar(o.value,p.pinType)||p.options!.slice(0,i).some(prior=>scalarEqual(prior.value,o.value))))return problem("invalid enum options.");
      if(p.defaultValue&&!p.options.some(o=>scalarEqual(o.value,p.defaultValue!)))return problem("default must be an enum option.");
    }else if(p.options!==undefined)return problem("options require enum control.");
    parameters.push(p);
  }
  return {ok:true,surface:{schema:PARAMETER_SURFACE_SCHEMA,parameters}};
}
export type ParameterDescriptor=BlueprintPublicParameter&{current:BlueprintParameterScalar;nodeKind:string;pinName:string;outsideRecommendedRange:boolean;currentInOptions?:boolean};
export function describeParameterSurface(graph:BlueprintGraph,catalog:readonly NodeSpec[]):{ok:true;parameters:ParameterDescriptor[]}|{ok:false;error:string} {
  if(graph.parameterSurface===undefined)return {ok:true,parameters:[]};
  const parsed=readParameterSurface(graph.parameterSurface);if(!parsed.ok)return parsed;
  try{graph=migrateNativePrimitivePorts(graph);}catch(error){return {ok:false,error:String(error)};}
  const nodes=new Map<string,NodeInstance>(),ambiguous=new Set<string>();for(const n of graph.nodes){if(nodes.has(n.id))ambiguous.add(n.id);nodes.set(n.id,n);}
  if(parsed.surface.parameters.some(p=>p.scope==="cluster")){
    const ids=new Set<string>(),owners=new Set<string>();
    for(const cluster of graph.clusters??[]){
      if(!text(cluster.id)||ids.has(cluster.id)||nodes.has(cluster.id)||!cluster.nodeIds.length)return {ok:false,error:"Invalid or ambiguous parameter cluster."};
      ids.add(cluster.id);
      for(const id of cluster.nodeIds){if(!nodes.has(id)||ambiguous.has(id)||owners.has(id))return {ok:false,error:"Missing or multiply-owned cluster member."};owners.add(id);}
    }
  }
  const specs=new Map(catalog.map(n=>[n.kind,n]));
  const inbound=new Set(graph.wires.map(w=>targetKey({nodeId:w.to_node,paramKey:w.to_pin,pinDirection:"Input"})));
  const result:ParameterDescriptor[]=[];
  for(const p of parsed.surface.parameters){
    const fail=(message:string)=>({ok:false as const,error:`${p.key}: ${message}`});
    const n=nodes.get(p.target.nodeId);if(!n||ambiguous.has(n.id))return fail("missing or ambiguous node.");
    if(p.scope==="cluster"&&!graph.clusters?.some(c=>c.id===p.clusterId&&c.nodeIds.includes(n.id)))return fail("target is outside its cluster.");
    const spec=specs.get(n.kind);const pin=(p.target.pinDirection==="Input"?spec?.inputs:sources.has(n.kind)&&p.target.paramKey==="value"?spec?.outputs:undefined)?.find(x=>x.id===p.target.paramKey&&x.pin_type===p.pinType);
    if(!pin||inbound.has(targetKey(p.target)))return fail("target is wired or not an editable scalar pin.");
    const current=n.params[p.target.paramKey]??pin.default_value;
    if(!isScalar(current,p.pinType))return fail("target has no portable current value.");
    result.push({...p,current,nodeKind:n.kind,pinName:pin.name,outsideRecommendedRange:typeof current.value==="number"&&(p.min!==undefined&&current.value<p.min||p.max!==undefined&&current.value>p.max),...(p.control==="enum"?{currentInOptions:p.options!.some(o=>scalarEqual(o.value,current))}:{})});
  }
  return {ok:true,parameters:result};
}
export function editableParameterPins(graph:BlueprintGraph,node:NodeInstance,spec:NodeSpec):{pin:PinDef;current:BlueprintParameterScalar}[]{
  try{graph=migrateNativePrimitivePorts(graph);}catch{return [];}
  node=graph.nodes.find(n=>n.id===node.id)??node;
  return [...spec.inputs,...(sources.has(node.kind)?spec.outputs.filter(p=>p.id==="value"):[])].flatMap(pin=>{
    const current=node.params[pin.id]??pin.default_value;
    return scalarTypes.includes(pin.pin_type as BlueprintPublicParameter["pinType"])&&isScalar(current,pin.pin_type as BlueprintPublicParameter["pinType"])&&!graph.wires.some(w=>w.to_node===node.id&&w.to_pin===pin.id)?[{pin,current}]:[];
  });
}
export function withPublicParameters(graph:BlueprintGraph,parameters:BlueprintPublicParameter[]):BlueprintGraph {
  return {...graph,parameterSurface:{schema:PARAMETER_SURFACE_SCHEMA,parameters}};
}
/** Structural editing prunes deleted or newly wired backing values in the same history step;
 * ungrouping promotes an existing cluster exposure to global without changing its identity. */
export function reconcilePublicParameters(before:BlueprintGraph,after:BlueprintGraph,catalog:readonly NodeSpec[]):BlueprintGraph {
  if(before.parameterSurface===undefined||after.parameterSurface===undefined||!describeParameterSurface(before,catalog).ok)return after;
  const read=readParameterSurface(after.parameterSurface);if(!read.ok)return after;
  let normalized:BlueprintGraph;try{normalized=migrateNativePrimitivePorts(after);}catch{return after;}
  const nodes=new Set(normalized.nodes.map(n=>n.id)),wired=new Set(normalized.wires.map(w=>targetKey({nodeId:w.to_node,paramKey:w.to_pin,pinDirection:"Input"})));
  let changed=false;
  const rows=read.surface.parameters.flatMap(p=>{
    if(!nodes.has(p.target.nodeId)||wired.has(targetKey(p.target))){changed=true;return [];}
    if(p.scope==="cluster"&&!after.clusters?.some(c=>c.id===p.clusterId&&c.nodeIds.includes(p.target.nodeId))){changed=true;const {clusterId:_,...rest}=p;return [{...rest,scope:"global" as const}];}
    return [p];
  });
  return changed?withPublicParameters(after,rows):after;
}
export function cloneClusterPublicParameters(graph:BlueprintGraph,copies:ReadonlyMap<string,string>,oldCluster:string|null,newCluster:string|null,allocate:()=>string,formulaDraftCopies?:Map<string,string>):BlueprintGraph {
  const read=readParameterSurface(graph.parameterSurface);if(!read.ok)return graph;
  const occupied=new Set(read.surface.parameters.flatMap(p=>[p.id,p.key]));
  const newRows=read.surface.parameters.flatMap(p=>{
    const nodeId=copies.get(p.target.nodeId);if(!nodeId)return [];
    if(p.formula&&!formulaDraftCopies)throw Error("Formula copy requires the native reference remapper.");
    let id=allocate();if(occupied.has(id)||!id)throw Error("Duplicate generated parameter ID.");occupied.add(id);
    formulaDraftCopies?.set(p.id,id);
    let key=p.key+"_copy";for(let i=2;occupied.has(key);i++)key=p.key+"_copy_"+i;occupied.add(key);
    const row={...structuredClone(p),id,key,target:{...p.target,nodeId}};
    if(p.scope==="cluster"){const owner=oldCluster!==null&&p.clusterId===oldCluster?newCluster:graph.clusters?.find(c=>c.nodeIds.includes(nodeId))?.id;if(owner)row.clusterId=owner;else{delete row.clusterId;row.scope="global";}}
    return [row];
  });
  return newRows.length?withPublicParameters(graph,[...read.surface.parameters,...newRows]):graph;
}
/** A formula-bearing clone is only a draft until the response covers every
 * copied formula row exactly. Never silently retain a source-cluster reference. */
export function applyClonedParameterFormulas(graph:BlueprintGraph,copies:ReadonlyMap<string,string>,formulas:Record<string,string>):BlueprintGraph {
  const read=readParameterSurface(graph.parameterSurface);if(!read.ok)throw Error(read.error);
  const targets=new Set(copies.values());
  const expected=read.surface.parameters.filter(p=>targets.has(p.id)&&p.formula).map(p=>p.id);
  if(expected.length!==Object.keys(formulas).length||expected.some(id=>!Object.prototype.hasOwnProperty.call(formulas,id)||typeof formulas[id]!=="string"||!formulas[id].trim()))throw Error("Incomplete native formula copy reply.");
  return withPublicParameters(graph,read.surface.parameters.map(p=>targets.has(p.id)&&p.formula?{...p,formula:formulas[p.id]}:p));
}
/** Materialize native derived values in the same authored metadata edit.
 * Native preview/Bake still recompute; this snapshot supports clearing a
 * formula without reverting to an old raw value. */
export function snapshotFormulaValues(graph:BlueprintGraph,descriptors:readonly ParameterDescriptor[]):BlueprintGraph {
  const values=new Map<string,Map<string,BlueprintParameterScalar>>();
  for(const p of descriptors)if(p.formula){let slots=values.get(p.target.nodeId);if(!slots){slots=new Map();values.set(p.target.nodeId,slots);}slots.set(p.target.paramKey,p.current);}
  return values.size?{...graph,nodes:graph.nodes.map(n=>values.has(n.id)?{...n,params:{...n.params,...Object.fromEntries(values.get(n.id)!)}}:n)}:graph;
}
export function displayNumber(value:number,p:BlueprintPublicParameter):number {const s=p.storageUnit??"unitless",d=p.displayUnit??s;return s===d?value:value*units[s][1]/units[d][1];}
export function storageNumber(value:number,p:BlueprintPublicParameter):BlueprintParameterScalar|undefined {
  const s=p.storageUnit??"unitless",d=p.displayUnit??s;let converted=s===d?value:value*units[d][1]/units[s][1];
  // Only absorb round-off introduced by the declared unit conversion. A true
  // fractional storage integer (including an ordinary unitless input) is invalid.
  if(p.pinType==="Int"&&s!==d&&Number.isFinite(converted)&&Math.abs(converted)<=Number.MAX_SAFE_INTEGER&&!Number.isSafeInteger(converted)){
    const integer=Math.round(converted),roundoff=Math.min(1e-9,2*Number.EPSILON*Math.max(1,Math.abs(converted)));
    if(Number.isSafeInteger(integer)&&Math.abs(converted-integer)<=roundoff)converted=integer;
  }
  const row={kind:p.pinType,value:converted};return isScalar(row,p.pinType)?row:undefined;
}
export function sliderDomain(p:BlueprintPublicParameter,node:NodeInstance):[number,number]|undefined {
  const min=p.min??(sources.has(node.kind)&&node.params.min&&"value" in node.params.min&&typeof node.params.min.value==="number"?node.params.min.value:undefined),max=p.max??(sources.has(node.kind)&&node.params.max&&"value" in node.params.max&&typeof node.params.max.value==="number"?node.params.max.value:undefined);
  return numeric(min)&&numeric(max)&&min<max?[displayNumber(min,p),displayNumber(max,p)]:undefined;
}
