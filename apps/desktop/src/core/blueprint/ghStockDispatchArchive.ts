import type { PinValue, Wire } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_DISPATCH_GUID = "d8332545-21b2-4716-96e3-8559a9876e17";
export const GH_DISPATCH_MISSING_SOURCE = "TomoMissingStockDispatchSources";
export const stockDispatchWireState = (wires: readonly Wire[]) => JSON.stringify(wires.map(w => [w.from_node,w.from_pin]));
type Direction = "in"|"out";
const key = (node:ArchiveNode) => archiveLabel(node).toLowerCase();
const find = (node:ArchiveNode, name:string) => archiveEntries(node).find(p=>key(p)===name);

export function stockDispatchPin(index:number,direction:Direction):string {
  return direction==="in" ? ["list","pattern"][index] ?? `in_${index}`
    : ["list_a","list_b"][index] ?? `out_${index}`;
}
function portDirection(node:ArchiveNode):Direction|undefined {
  const name=key(node);
  if (name==="param_input"||name==="inputparam") return "in";
  if (name==="param_output"||name==="outputparam") return "out";
}
function portIndex(node:ArchiveNode,i:number) {
  return /^\d+$/.test(node.attrs.index??"") ? Number(node.attrs.index) : i;
}
const get=(n:ArchiveNode,field:string)=>archiveEntries(n).filter(p=>key(p)===field);
const count=(n:ArchiveNode)=>/^\d+$/.test(n.text.trim())?Number(n.text):undefined;
const code=(n:ArchiveNode)=>n.attrs.type_code??n.attrs.type;
function bool(n:ArchiveNode):boolean|undefined {
  if(code(n)!=="1"||n.children.length)return;
  const text=n.text.trim().toLowerCase();
  if(text==="true")return true;
  if(text==="false")return false;
}
const item = (name:string,type:string,text:string,index?:number):ArchiveNode => (
  {tag:"item",attrs:{name,type,...(index===undefined?{}:{index:String(index)})},text,children:[]}
);

export function inspectStockDispatch(root:ArchiveNode) {
  const container=find(root,"container");
  if (!container||find(root,"guid")?.text.toLowerCase()!==GH_DISPATCH_GUID) return;
  const portSection=find(container,"parameterdata")??container;
  const entries=archiveEntries(portSection);
  const inputs=new Map(entries.filter(n=>portDirection(n)==="in").map((n,i)=>[stockDispatchPin(portIndex(n,i),"in"),n]));
  const outputs=new Map(entries.filter(n=>portDirection(n)==="out").map((n,i)=>[stockDispatchPin(portIndex(n,i),"out"),n]));
  const inputsState = new Map([...inputs].map(([pin,param]) => {
    const sources = get(param,"source").map(n => n.text.toLowerCase());
    return [pin,{sources,expected:Math.max(sources.length,...get(param,"sourcecount").map(p=>count(p) ?? 0))}] as const;
  }));
  const missing = new Set<string>();
  try {
    const saved: unknown = JSON.parse(find(container,GH_DISPATCH_MISSING_SOURCE.toLowerCase())?.text ?? "null");
    if (saved && typeof saved === "object")
      for (const [pin,{sources}] of inputsState)
        if ((saved as Record<string, unknown>)[pin] === JSON.stringify(sources)) missing.add(pin);
  } catch { /* No well-formed prior missing-source marker. */ }
  return {root,container,portSection,inputs,outputs,inputsState,missing};
}

export function readStockDispatchArchive(value:PinValue|undefined) {
  if(value?.kind!=="String")return;
  try{return inspectStockDispatch(JSON.parse(value.value));}
  catch{/* Not a stock Dispatch archive. */}
}

const validCount=(node:ArchiveNode, expected:number)=>{
  const fields=get(node,"count");
  return fields.length===0||fields.length===1&&count(fields[0])===expected;
};
export function stockDispatchPlainPort(port: ArchiveNode): boolean {
  const flags=archiveEntries(port).filter(n=>["reverse","graft","simplify"].includes(key(n)));
  return flags.every(n=>bool(n)===false) && archiveEntries(port)
    .filter(n=>["mapping","datamapping"].includes(key(n))).every(n=>count(n)===0);
}
function flatData(port:ArchiveNode) {
  const raw = get(port,"persistentdata");
  if(raw.length===0)return {kind:"absent"} as const;
  const branches=raw.length===1?get(raw[0],"branch"):[];
  if(branches.length!==1||!validCount(raw[0],1)||
    archiveEntries(raw[0]).some(n=>!["count","branch"].includes(key(n))))return {kind:"raw"} as const;
  const branch=branches[0],cells=get(branch,"item"),paths=get(branch,"path");
  if(!validCount(branch,cells.length)||paths.length>1||
    archiveEntries(branch).some(n=>!["count","path","item"].includes(key(n))))return {kind:"raw"} as const;
  const ordered=new Map<number,ArchiveNode>();
  for(const [i,cell] of cells.entries()){
    const index=portIndex(cell,i), datum=archiveEntries(cell);
    if(datum.length!==1||index>=cells.length||ordered.has(index))return {kind:"raw"} as const;
    ordered.set(index,datum[0]);
  }
  return {kind:"flat",path:paths[0]?.text,value:cells.map((_,i)=>ordered.get(i)!)} as const;
}

function storedMask(port:ArchiveNode) {
  const data=flatData(port);
  if(data.kind!=="flat")return data;
  const mask=data.value.map(item=>key(item)==="boolean"?bool(item):undefined);
  return mask.every((v):v is boolean=>v!==undefined)?{...data,value:mask}:{kind:"raw"} as const;
}
function coordinate(n:ArchiveNode) {
  if(key(n)!=="coordinate"||code(n)!=="51")return;
  const children=n.children,parts=children.length===0?n.text.split(","):
    ["x","y","z"].map(axis=>children.find(c=>key(c)===axis)?.text??"");
  if(parts.length!==3||children.length!==0&&children.length!==3||
    parts.some(p=>!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(p.trim())))return;
  const [x,y,z]=parts.map(Number);
  if([x,y,z].every(Number.isFinite))return {x,y,z};
}
// No Point/Vector cast and no flattening of branch topology.
export function stockDispatchStoredPoints(port:ArchiveNode) {
  const data=flatData(port);
  if(data.kind!=="flat"||data.path!=="{0}"||!data.value.length)return;
  const points=data.value.map(coordinate);
  if(points.every((p):p is {x:number;y:number;z:number}=>p!==undefined))return points;
}

export function stockDispatchEditedMask(value:PinValue|undefined): boolean[]|undefined {
  if(value?.kind!=="String")return;
  const tokens=value.value.split(/[,;\s]+/).map(t=>t.replace(/^[\[\]()"']+|[\[\]()"']+$/g,"").toLowerCase()).filter(Boolean);
  const values=tokens.map(t=>{
    if(["1","true","t","yes","y"].includes(t))return true;
    if(["0","false","f","no","n"].includes(t))return false;
    if(/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:e[+-]?\d+)?$/.test(t)&&Number.isFinite(Number(t)))return Number(t)!==0;
  });
  if(values.length&&values.every((v):v is boolean=>v!==undefined))return values;
}

// The importer must also pass real wire incidence (archive-level links may
// not be represented inline). Dormant bits stay readable but never resolved.
export function stockDispatchMask(archive:NonNullable<ReturnType<typeof inspectStockDispatch>>, hasLivePattern=false) {
  const port=archive.inputs.get("pattern");
  if(!port)return {kind:hasLivePattern?"connected":"absent"} as const;
  const authored=storedMask(port), invert=get(port,"invertbooleans");
  const inversion=invert.length===0?false:invert.length===1?bool(invert[0]):undefined;
  const wire=archive.inputsState.get("pattern")!;
  if(hasLivePattern||wire.expected>0||archive.missing.has("pattern"))
    return {kind:"connected",authored,inversion,sources:wire.sources,expected:Math.max(Number(hasLivePattern),wire.expected)} as const;
  if(inversion===undefined||!stockDispatchPlainPort(port)||get(port,"sourcecount").some(n=>count(n)===undefined))
    return {kind:"raw",authored,inversion} as const;
  if(authored.kind!=="flat")return {kind:authored.kind,authored,inversion} as const;
  if(authored.value.length===0)return {kind:"raw",authored,inversion} as const;
  return {kind:"flat",authored,inversion,effective:authored.value.map(bit=>bit!==inversion)} as const;
}

// GH_IO's binary type 80 is decoded as a dotted triple. Its GHX grammar
// explicitly names Major, Minor and Revision; retain versions inside this
// stock archive without changing the shared generic writer.
function ghxVersionFields(node:ArchiveNode):ArchiveNode {
  if((node.attrs.type_code??node.attrs.type)==="80") {
    const attrs={...node.attrs,type_name:"gh_version"};
    if(node.children.length)return {...node,attrs};
    const parts=node.text.split(".");
    if(parts.length===3&&parts.every(v=>/^-?\d+$/.test(v)))
      return {...node,attrs,children:["Major","Minor","Revision"].map((tag,i)=>({tag,attrs:{},text:parts[i],children:[]}))};
    return {...node,attrs};
  }
  return node.children.length?{...node,children:node.children.map(ghxVersionFields)}:node;
}

function rewriteDispatchFlatData(fields:ArchiveNode[],values:readonly ArchiveNode[]) {
  const index=fields.findIndex(n=>key(n)==="persistentdata");
  const tree=fields[index],branch=get(tree,"branch")[0];
  const cells=values.map((value,i):ArchiveNode=>({tag:"chunk",attrs:{name:"Item",index:String(i)},text:"",children:[value]}));
  const keep=archiveEntries(branch).filter(n=>!["count","item"].includes(key(n)));
  fields[index]={...tree,children:archiveEntries(tree).map(n=>n===branch?
    {...branch,children:[...keep,item("Count","3",String(cells.length)),...cells]}:n)};
}

export function stockDispatchArchiveXml(archive:NonNullable<ReturnType<typeof inspectStockDispatch>>,
  index:number, instance:string, position:readonly[number,number],
  portGuid:(pin:string,direction:Direction)=>string,
  sourcesFor:(pin:string)=>string[], missing:ReadonlySet<string>, editInversion?:boolean,
  editEffectiveMask?:readonly boolean[], editPoints?:readonly {x:number;y:number;z:number}[]):string {
  const {root,container,portSection}=archive;
  let inputIndex=0,outputIndex=0;
  const rewrite=(port:ArchiveNode) => {
    const direction=portDirection(port);
    if(!direction)return port;
    const pin=stockDispatchPin(portIndex(port,direction==="in"?inputIndex++:outputIndex++),direction);
    const sources=direction==="in"?sourcesFor(pin):[];
    const edit=direction==="in"&&pin==="pattern"&&editInversion!==undefined;
    const retained=archiveEntries(port).filter(p=>!["instanceguid","source","sourcecount"].includes(key(p))&&
      !(edit&&key(p)==="invertbooleans"));
    if(edit)retained.push(item("InvertBooleans","1",editInversion?"True":"False"));
    const mask=stockDispatchMask(archive);
    if(direction==="in"&&pin==="pattern"&&editEffectiveMask?.length&&sources.length===0&&mask.kind==="flat"){
      const inverter=editInversion??mask.inversion;
      rewriteDispatchFlatData(retained,editEffectiveMask.map(bit=>item("boolean","1",bit!==inverter?"True":"False")));
    }
    if(direction==="in"&&pin==="list"&&editPoints&&sources.length===0&&stockDispatchStoredPoints(port))
      rewriteDispatchFlatData(retained,editPoints.map(p=>item("Coordinate","51",[p.x,p.y,p.z].join(","))));
    return {...port,children:[...retained,item("InstanceGuid","9",portGuid(pin,direction)),
      item("SourceCount","3",String(sources.length)),...sources.map((src,i)=>item("Source","9",src,i))]};
  };
  const content=archiveEntries(container).flatMap(n=>{
    if(key(n)===GH_DISPATCH_MISSING_SOURCE.toLowerCase())return [];
    if(key(n)==="instanceguid")return [{...n,text:instance}];
    if(key(n)==="attributes")return [{...n,children:archiveEntries(n).map(field=>{
      if(key(field)==="pivot")return {...field,children:[],text:position.join(",")};
      if(key(field)!=="bounds")return field;
      if(field.children.length)return {...field,children:field.children.map(axis=>{
        const value=key(axis)==="x"?position[0]:key(axis)==="y"?position[1]:undefined;
        return value===undefined?axis:{...axis,text:String(value)};
      })};
      const rect=field.text.split(",");
      return rect.length===4?{...field,text:[...position,...rect.slice(2)].join(",")}:field;
    })}];
    if(portSection!==container&&n===portSection)return [{...n,children:archiveEntries(n).map(rewrite)}];
    return [portSection===container?rewrite(n):n];
  });
  const activeMissing=[...missing].filter(pin=>archive.inputs.has(pin));
  if(activeMissing.length)content.push(item(GH_DISPATCH_MISSING_SOURCE,"10",JSON.stringify(Object.fromEntries(
    activeMissing.map(pin=>[pin,JSON.stringify(sourcesFor(pin).map(s=>s.toLowerCase()))])))));
  return xmlChunk(ghxVersionFields({...root,attrs:{...root.attrs,index:String(index)},children:archiveEntries(root)
    .map(n=>n===container?{...container,children:content}:n)})).replace(/\r/g,"&#13;");
}
