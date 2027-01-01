import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_ROTATE3D_GUID = "3dfb9a77-6e05-4016-9f20-94f78607d672";
export const STOCK_ROTATE3D_EXPORT = "gh.stock_rotate_3d";
export const ROTATE3D_MISSING_SOURCE = "TomoMissingRotate3DSources";
export const ROTATE3D_RADIANS_TO_DEGREES = 180 / Math.PI;
export const ROTATE3D_INPUTS = ["geometry","angle","center","axis"] as const;
export const ROTATE3D_OUTPUTS = ["geometry","transform"] as const;
type Direction = "in" | "out";
const key=(node:ArchiveNode)=>archiveLabel(node).toLowerCase();
const field=(node:ArchiveNode,keyName:string)=>archiveEntries(node).find(n=>key(n)===keyName);
const item=(name:string,type:string,text:string,index?:number):ArchiveNode=>({
  tag:"Item",attrs:{name,type,...(index===undefined?{}:{index:String(index)})},text,children:[],
});
const fields = (node:ArchiveNode) => archiveEntries(node);
const slot=(node:ArchiveNode,index:number)=>/^\d+$/.test(node.attrs.index??"")?Number(node.attrs.index):index;
function direction(node:ArchiveNode):Direction|undefined {
  const name=key(node);
  return ["param_input","inputparam"].includes(name)?"in":["param_output","outputparam"].includes(name)?"out":undefined;
}
export function rotate3dPin(index:number,dir:Direction):string {
  return (dir==="in"?ROTATE3D_INPUTS:ROTATE3D_OUTPUTS)[index]??`${dir}_${index}`;
}
export type Rotate3DAngleUnit = "radians"|"degrees";

function finite(text:string) {
  const value=text.trim();
  if(!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(value)) return;
  const n=Number(value);
  if(Number.isFinite(n)) return n;
}
export function rotate3dDegrees(angle:number,unit:Rotate3DAngleUnit):number|undefined {
  const degrees=unit==="radians"?angle*ROTATE3D_RADIANS_TO_DEGREES:angle;
  if(Number.isFinite(degrees)) return degrees;
}

function only(parent:ArchiveNode,name:"branch"|"item"):ArchiveNode|undefined {
  const entries=fields(parent);
  const allowed=name==="branch"?["count","branch"]:["count","path","item"];
  const rows=entries.filter(n=>key(n)===name), counts=entries.filter(n=>key(n)==="count");
  if(rows.length===1&&!entries.some(n=>!allowed.includes(key(n)))&&
    (!counts.length||counts.length===1&&counts[0].text.trim()==="1")) return rows[0];
}

function scalarDatum(port:ArchiveNode|undefined):ArchiveNode|undefined {
  if(!port) return;
  const trees=fields(port).filter(n=>key(n)==="persistentdata");
  if(trees.length!==1)return;
  const branch=only(trees[0],"branch"), leaf=branch&&only(branch,"item");
  const data=leaf&&fields(leaf);
  if(data?.length===1) return data[0];
}

function typedTriplet(n:ArchiveNode|undefined, type:"coordinate"|"vector") {
  if(!n||key(n)!==type||(n.attrs.type_code??n.attrs.type)!=="51")return;
  const fields=archiveEntries(n);
  const values=fields.length?["x","y","z"].map(axis=>{
    const matches=fields.filter(f=>key(f)===axis&&!f.children.length);
    return matches.length===1?finite(matches[0].text):undefined;
  }):n.text.split(",").map(finite);
  const [x,y,z]=values;
  if(values.length!==3||(fields.length!==0&&fields.length!==3)||x===undefined||y===undefined||z===undefined)return;
  return {x,y,z};
}
function angleUnit(port:ArchiveNode|undefined):Rotate3DAngleUnit|undefined {
  const unit=port&&field(port,"usedegrees")?.text.trim().toLowerCase();
  return unit==="true"||unit==="1"?"degrees":unit==="false"||unit==="0"?"radians":undefined;
}

export function inspectStockRotate3D(root:ArchiveNode) {
  const container=field(root,"container");
  if(!container||field(root,"guid")?.text.toLowerCase()!==GH_ROTATE3D_GUID)return;
  const ports=field(container,"parameterdata")??container;
  const inFields=fields(ports).filter(p=>direction(p)==="in"),outFields=fields(ports).filter(p=>direction(p)==="out");
  const inputs=new Map(inFields.map((p,i)=>[rotate3dPin(slot(p,i),"in"),p]));
  const outputs=new Map(outFields.map((p,i)=>[rotate3dPin(slot(p,i),"out"),p]));
  const canonical=inFields.length===4&&outFields.length===2&&ROTATE3D_INPUTS.every(p=>inputs.has(p))&&ROTATE3D_OUTPUTS.every(p=>outputs.has(p));
  const a=inputs.get("angle"), angle=scalarDatum(a);
  const code=angle&&(angle.attrs.type_code??angle.attrs.type);
  const value=angle&&key(angle)==="number"&&!angle.children.length&&(code==="6"||code==="5")?finite(angle.text):undefined;
  const unit=angleUnit(a);
  const missing=new Set<string>();
  const marker=field(container,ROTATE3D_MISSING_SOURCE.toLowerCase());
  if(marker) {
    try {
      const saved:unknown=JSON.parse(marker.text);
      if(saved&&typeof saved==="object") for(const [pin,active] of Object.entries(saved)) {
        const port=inputs.get(pin);
        if(!port||!Array.isArray(active))continue;
        const current=fields(port).filter(n=>key(n)==="source").map(n=>n.text.toLowerCase()).sort();
        if(JSON.stringify(current)===JSON.stringify(active))missing.add(pin);
      }
    } catch { /* Missing-source metadata is not an execution prerequisite. */ }
  }
  return {root,container,ports,inputs,outputs,canonical,missing,angleUnit:unit,angle:unit&&value!==undefined?{unit,value}:undefined,
    center:typedTriplet(scalarDatum(inputs.get("center")),"coordinate"),
    axis:typedTriplet(scalarDatum(inputs.get("axis")),"vector"),
  };
}

export function readStockRotate3DArchive(value:PinValue|undefined) {
  if(value?.kind!=="String")return;
  try{return inspectStockRotate3D(JSON.parse(value.value));}
  catch{/* Not a valid original Rotate 3D archive. */}
}

type Vec = Extract<PinValue,{kind:"Vec3"}>["value"];
type Edits = {angle?:number;center?:Vec;axis?:Vec};
const axisKeys = ["x","y","z"] as const;
const numText = (v:number)=>Object.is(v,-0)?"-0":String(v);
const vecEq=(a:Vec,b:Vec|undefined)=>!!b&&axisKeys.every(k=>Object.is(a[k],b[k]));

function editedData(port:ArchiveNode, datum:ArchiveNode):ArchiveNode {
  const old=field(port,"persistentdata"), branch=old&&only(old,"branch"), leaf=branch&&only(branch,"item");
  if(old&&branch&&leaf)
    return {...old,children:fields(old).map(b=>b!==branch?b:{...b,children:fields(b).map(row=>row!==leaf?row:{...row,children:[datum]})})};
  const chunk=(name:string,children:ArchiveNode[],i?:number):ArchiveNode=>(
    {tag:"chunk",attrs:{name,...(i===undefined?{}:{index:String(i)})},text:"",children});
  return chunk("PersistentData",[item("Count","3","1"),chunk("Branch",[
    item("Count","3","1"),item("Path","10","{0}"),chunk("Item",[datum],0),
  ],0)]);
}

export function stockRotate3DXml(archive:NonNullable<ReturnType<typeof inspectStockRotate3D>>,
  index:number,instance:string,position:readonly[number,number],
  portGuid:(pin:string,dir:Direction)=>string,sourcesFor:(pin:string)=>string[],
  missing:ReadonlySet<string>, edits?:Edits):string {
  const {root,container,ports}=archive;
  let inIndex=0,outIndex=0;
  const rewrite=(p:ArchiveNode)=>{
    const dir=direction(p);
    if(!dir)return p;
    const pin=rotate3dPin(slot(p,dir==="in"?inIndex++:outIndex++),dir);
    const sources=dir==="in"?sourcesFor(pin):[];
    let content=fields(p).filter(n=>!["instanceguid","source","sourcecount"].includes(key(n)));
    let replacement:ArchiveNode|undefined;
    if(pin==="angle"&&dir==="in"&&edits?.angle!==undefined&&
       (!archive.angle||!Object.is(edits.angle,rotate3dDegrees(archive.angle.value,archive.angle.unit)))) {
      const v=archive.angleUnit==="radians"?edits.angle/ROTATE3D_RADIANS_TO_DEGREES:edits.angle;
      replacement=item("number","6",numText(v));
    }
    if(dir==="in"&&(pin==="center"||pin==="axis")&&edits?.[pin]&&!vecEq(edits[pin],archive[pin]))
      replacement=item(pin==="center"?"Coordinate":"vector","51",axisKeys.map(k=>numText(edits[pin]![k])).join(","));
    if(replacement)content=[...content.filter(n=>key(n)!=="persistentdata"),editedData(p,replacement)];
    return {...p,children:[...content,item("InstanceGuid","9",portGuid(pin,dir)),item("SourceCount","3",String(sources.length)),
      ...sources.map((source,i)=>item("Source","9",source,i))]};
  };
  const children=fields(container).flatMap(n=>{
    if(key(n)===ROTATE3D_MISSING_SOURCE.toLowerCase())return[];
    if(key(n)==="instanceguid")return[{...n,text:instance}];
    if(key(n)==="attributes")return[{...n,children:fields(n).map(p=>key(p)==="pivot"?
      {...p,children:[],text:position.join(",")}:p)}];
    if(ports!==container&&n===ports)return[{...n,children:fields(n).map(rewrite)}];
    return[ports===container?rewrite(n):n];
  });
  if(missing.size)children.push(item(ROTATE3D_MISSING_SOURCE,"10",JSON.stringify(Object.fromEntries(
    [...missing].map(pin=>[pin,sourcesFor(pin).map(s=>s.toLowerCase()).sort()])))));
  return xmlChunk({...root,attrs:{...root.attrs,index:String(index)},children:fields(root).map(n=>n===container?{...container,children}:n)})
    .replace(/\r/g,"&#13;");
}

export const rotate3dWireState=(wire:readonly Wire[])=>JSON.stringify(wire.map(w=>[w.from_node,w.from_pin,w.to_pin]));

export function rotate3dEdits(node:NodeInstance):Edits {
  const triple=(p:PinValue|undefined)=>p?.kind==="Vec3"&&axisKeys.every(k=>Number.isFinite(p.value[k]))?p.value:undefined;
  const a=node.params.angle_deg;
  return {angle:a?.kind==="Float"&&Number.isFinite(a.value)?a.value:undefined,
    center:triple(node.params.origin),axis:triple(node.params.axis)};
}

// Native radians adapters are reversible only while the owned multiply
// still carries exactly the witnessed factor and one current source.
export function foldStockRotate3D(graph:BlueprintGraph):BlueprintGraph {
  const nodes=new Map(graph.nodes.map(n=>[n.id,n])), into=new Map<string,Wire[]>(),out=new Map<string,Wire[]>();
  for(const w of graph.wires){
    const input=into.get(w.to_node)??[];input.push(w);into.set(w.to_node,input);
    const output=out.get(w.from_node)??[];output.push(w);out.set(w.from_node,output);
  }
  const remove=new Set<string>(), replacements=new Map<string,NodeInstance>(), routes=new Map<Wire,Wire|null>();
  for(const node of graph.nodes){
    if(node.kind!=="transform.rotate_axis"||!readStockRotate3DArchive(node.params.gh_stock_rotate3d_original))continue;
    const ins=into.get(node.id)??[],outs=out.get(node.id)??[];
    if(ins.some(w=>!["geometry","origin","axis","angle_deg"].includes(w.to_pin))||outs.some(w=>w.from_pin!=="geometry"))continue;
    const receipt=node.params.gh_stock_rotate3d_adapter;
    if(receipt?.kind==="String"){
      const helper=nodes.get(receipt.value), incoming=into.get(receipt.value)??[], outgoing=out.get(receipt.value)??[];
      const output=outgoing[0],input=incoming[0], factor=helper?.params.b;
      if(helper?.kind!=="math.mul"||factor?.kind!=="Float"||factor.value!==ROTATE3D_RADIANS_TO_DEGREES||
        incoming.length!==1||input.to_pin!=="a"||outgoing.length!==1||output.to_node!==node.id||
        output.from_pin!=="result"||output.to_pin!=="angle_deg")continue;
      remove.add(helper.id);
      routes.set(input,{...input,to_node:node.id,to_pin:"angle"});
      routes.set(output,null);
    }
    for(const w of ins){
      if(!routes.has(w))routes.set(w,{...w,to_pin:w.to_pin==="origin"?"center":w.to_pin==="angle_deg"?"angle":w.to_pin});
    }
    replacements.set(node.id,{...node,kind:STOCK_ROTATE3D_EXPORT});
  }
  return replacements.size?{...graph,nodes:graph.nodes.filter(n=>!remove.has(n.id)).map(n=>replacements.get(n.id)??n),
    wires:graph.wires.flatMap(w=>routes.has(w)?routes.get(w)??[]:w)}:graph;
}
