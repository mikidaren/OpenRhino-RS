import type { PinValue, Wire } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_CONSTRUCT_PLANE_GUID = "bc3e379e-7206-4e7b-b63a-ff61f4b38a3e";
export const GH_CONSTRUCT_PLANE_MISSING = "TomoMissingConstructPlaneSources";
export const CONSTRUCT_PLANE_INPUTS = ["origin","x_axis","y_axis"] as const;
export const constructPlaneWireState = (wires: readonly Wire[]) => JSON.stringify(wires.map(w => [w.from_node,w.from_pin]));
type Direction="in"|"out";
const key=(n:ArchiveNode)=>archiveLabel(n).toLowerCase();
const field=(p:ArchiveNode,name:string)=>archiveEntries(p).find(n=>key(n)===name);
function direction(p:ArchiveNode):Direction|undefined {
  if(["param_input","inputparam"].includes(key(p)))return "in";
  if(["param_output","outputparam"].includes(key(p)))return "out";
}
const index=(n:ArchiveNode,i:number)=>/^\d+$/.test(n.attrs.index??"")?Number(n.attrs.index):i;
export const constructPlanePin=(i:number,dir:Direction):string=>
  dir==="in"?CONSTRUCT_PLANE_INPUTS[i]??`in_${i}`:i===0?"plane":`out_${i}`;
const item=(name:string,type:string,text:string,i?:number):ArchiveNode=>(
  {tag:"Item",attrs:{name,type,...(i===undefined?{}:{index:String(i)})},text,children:[]});
const sources=(port:ArchiveNode)=>archiveEntries(port).filter(n=>key(n)==="source").map(n=>n.text.toLowerCase());

function asNumber(text:string) {
  const raw=text.trim();
  if(!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(raw))return;
  const parsed=Number(raw);
  if(Number.isFinite(parsed))return parsed;
}
function onlyChild(parent:ArchiveNode|undefined,name:"branch"|"item") {
  if(!parent)return;
  const terms=archiveEntries(parent);
  if(terms.some(n=>!(name==="branch"?["count","branch"]:["count","path","item"]).includes(key(n))))return;
  const matches=terms.filter(n=>key(n)===name),counts=terms.filter(n=>key(n)==="count");
  if(matches.length===1&&(!counts.length||counts.length===1&&counts[0].text.trim()==="1"))return matches[0];
}
function dormantTriple(port:ArchiveNode|undefined, expected:"coordinate"|"vector"){
  if(!port)return;
  const trees=archiveEntries(port).filter(p=>key(p)==="persistentdata");
  if(trees.length!==1)return;
  const leaf=onlyChild(onlyChild(trees[0],"branch"),"item");
  const data=leaf&&archiveEntries(leaf);
  if(data?.length!==1)return;
  const [v]=data;
  if(key(v)!==expected||(v.attrs.type_code??v.attrs.type)!=="51")return;
  const entries=archiveEntries(v), values=entries.length?["x","y","z"].map(axis=>{
    const matching=entries.filter(p=>key(p)===axis&&!p.children.length);
    return matching.length===1?asNumber(matching[0].text):undefined;
  }):v.text.split(",").map(asNumber);
  const [x,y,z]=values;
  if(values.length!==3||(entries.length!==0&&entries.length!==3)||x===undefined||y===undefined||z===undefined)return;
  return {x,y,z}; // Raw Point or Vector data, NOT a normalized frame.
}

export function inspectStockConstructPlane(root:ArchiveNode) {
  const container=field(root,"container");
  if(!container||field(root,"guid")?.text.toLowerCase()!==GH_CONSTRUCT_PLANE_GUID)return;
  const section=field(container,"parameterdata")??container;
  const entries=archiveEntries(section);
  const inputs=new Map(entries.filter(p=>direction(p)==="in").map((p,i)=>[constructPlanePin(index(p,i),"in"),p]));
  const outputs=new Map(entries.filter(p=>direction(p)==="out").map((p,i)=>[constructPlanePin(index(p,i),"out"),p]));
  const currentSources=new Map([...inputs].map(([pin,p])=>[pin,sources(p)]));
  const expectedSources=new Map([...inputs].map(([pin,p])=>{
    const count=field(p,"sourcecount")?.text.trim();
    return [pin,Math.max(currentSources.get(pin)?.length??0,count&&/^\d+$/.test(count)?Number(count):0)];
  }));
  const missing=new Set<string>(), marker=field(container,GH_CONSTRUCT_PLANE_MISSING.toLowerCase());
  if(marker){
    try{
      const saved:unknown=JSON.parse(marker.text);
      if(saved&&typeof saved==="object")for(const [pin,savedSources] of Object.entries(saved)){
        const current=currentSources.get(pin);
        if(current&&Array.isArray(savedSources)&&JSON.stringify([...current].sort())===JSON.stringify(savedSources))missing.add(pin);
      }
    }catch{/* Invalid archive metadata is not a permanent gate. */}
  }
  const dormant={
    origin:dormantTriple(inputs.get("origin"),"coordinate"),
    x_axis:dormantTriple(inputs.get("x_axis"),"vector"),
    y_axis:dormantTriple(inputs.get("y_axis"),"vector"),
  };
  return {root,container,section,inputs,outputs,currentSources,expectedSources,missing,dormant};
}

export function readStockConstructPlaneArchive(value:PinValue|undefined){
  if(value?.kind!=="String")return;
  try{return inspectStockConstructPlane(JSON.parse(value.value));}
  catch{/* Not an original stock Construct Plane record. */}
}

export function stockConstructPlaneXml(archive:NonNullable<ReturnType<typeof inspectStockConstructPlane>>,
  order:number,instance:string,position:readonly[number,number],
  portGuid:(pin:string,dir:Direction)=>string,sourcesFor:(pin:string)=>string[],
  missing:ReadonlySet<string>):string {
  const {root,container,section}=archive;
  let ins=0,outs=0;
  const rewrite=(port:ArchiveNode)=>{
    const dir=direction(port);
    if(!dir)return port;
    const pin=constructPlanePin(index(port,dir==="in"?ins++:outs++),dir);
    const wires=dir==="in"?sourcesFor(pin):[];
    const retained=archiveEntries(port).filter(n=>!["instanceguid","source","sourcecount"].includes(key(n)));
    return {...port,children:[...retained,item("InstanceGuid","9",portGuid(pin,dir)),
      item("SourceCount","3",String(wires.length)),...wires.map((src,i)=>item("Source","9",src,i))]};
  };
  const fields=archiveEntries(container).flatMap(n=>{
    if(key(n)===GH_CONSTRUCT_PLANE_MISSING.toLowerCase())return [];
    if(key(n)==="instanceguid")return [{...n,text:instance}];
    if(key(n)==="attributes")return [{...n,children:archiveEntries(n).map(p=>{
      if(key(p)==="pivot")return {...p,children:[],text:position.join(",")};
      if(key(p)!=="bounds")return p;
      if(p.children.length)return {...p,children:p.children.map(axis=>{
        const dim=key(axis)==="x"?position[0]:key(axis)==="y"?position[1]:undefined;
        return dim===undefined?axis:{...axis,text:String(dim)};
      })};
      const rect=p.text.split(",");
      return rect.length===4?{...p,text:[...position,...rect.slice(2)].join(",")}:p;
    })}];
    if(section!==container&&n===section)return [{...n,children:archiveEntries(n).map(rewrite)}];
    return [section===container?rewrite(n):n];
  });
  if(missing.size)fields.push(item(GH_CONSTRUCT_PLANE_MISSING,"10",JSON.stringify(Object.fromEntries(
    [...missing].map(pin=>[pin,sourcesFor(pin).map(s=>s.toLowerCase()).sort()])))));
  return xmlChunk({...root,attrs:{...root.attrs,index:String(order)},children:archiveEntries(root)
    .map(n=>n===container?{...container,children:fields}:n)}).replace(/\r/g,"&#13;");
}
