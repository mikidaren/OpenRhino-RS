import type { PinValue, Wire } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_AREA_GUID = "2e205f24-9279-47b2-b414-d06dcd0b21a7";
export const GH_AREA_MISSING_SOURCE = "TomoMissingStockAreaSources";
export const stockAreaWireState = (wires: readonly Wire[]) => JSON.stringify(wires.map(w => [w.from_node,w.from_pin]));
type Direction = "in"|"out";
const key = (node:ArchiveNode) => archiveLabel(node).toLowerCase();
const find = (node:ArchiveNode, name:string) => archiveEntries(node).find(p=>key(p)===name);

export function stockAreaPin(index:number,direction:Direction):string {
  return direction==="in" ? index===0 ? "geometry" : `in_${index}`
    : ["area","centroid"][index] ?? `out_${index}`;
}
function portDirection(node:ArchiveNode):Direction|undefined {
  const name=key(node);
  if (name==="param_input"||name==="inputparam") return "in";
  if (name==="param_output"||name==="outputparam") return "out";
}
function portIndex(node:ArchiveNode,i:number) {
  return /^\d+$/.test(node.attrs.index??"") ? Number(node.attrs.index) : i;
}
const item = (name:string,type:string,text:string,index?:number):ArchiveNode => (
  {tag:"item",attrs:{name,type,...(index===undefined?{}:{index:String(index)})},text,children:[]}
);

export function inspectStockArea(root:ArchiveNode) {
  const container=find(root,"container");
  if (!container||find(root,"guid")?.text.toLowerCase()!==GH_AREA_GUID) return;
  const portSection=find(container,"parameterdata")??container;
  const entries=archiveEntries(portSection);
  const inputs=new Map(entries.filter(n=>portDirection(n)==="in").map((n,i)=>[stockAreaPin(portIndex(n,i),"in"),n]));
  const outputs=new Map(entries.filter(n=>portDirection(n)==="out").map((n,i)=>[stockAreaPin(portIndex(n,i),"out"),n]));
  const geometry=inputs.get("geometry");
  const sources=geometry?archiveEntries(geometry).filter(n=>key(n)==="source").map(n=>n.text.toLowerCase()):[];
  const declared=geometry&&find(geometry,"sourcecount")?.text.trim();
  const expected=declared&&/^\d+$/.test(declared)?Number(declared):sources.length;
  const missing=find(container,GH_AREA_MISSING_SOURCE.toLowerCase())?.text===JSON.stringify([...sources].sort());
  return {root,container,portSection,inputs,outputs,sources,expected,missing};
}

export function readStockAreaArchive(value:PinValue|undefined) {
  if(value?.kind!=="String")return;
  try{return inspectStockArea(JSON.parse(value.value));}
  catch{/* Not a stock Area archive. */}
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

export function stockAreaArchiveXml(archive:NonNullable<ReturnType<typeof inspectStockArea>>,
  index:number, instance:string, position:readonly[number,number],
  portGuid:(pin:string,direction:Direction)=>string,
  sourcesFor:(pin:string)=>string[], missing:boolean):string {
  const {root,container,portSection}=archive;
  let inputIndex=0,outputIndex=0;
  const rewrite=(port:ArchiveNode) => {
    const direction=portDirection(port);
    if(!direction)return port;
    const pin=stockAreaPin(portIndex(port,direction==="in"?inputIndex++:outputIndex++),direction);
    const sources=direction==="in"?sourcesFor(pin):[];
    const retained=archiveEntries(port).filter(p=>!["instanceguid","source","sourcecount"].includes(key(p)));
    return {...port,children:[...retained,item("InstanceGuid","9",portGuid(pin,direction)),
      item("SourceCount","3",String(sources.length)),...sources.map((src,i)=>item("Source","9",src,i))]};
  };
  const content=archiveEntries(container).flatMap(n=>{
    if(key(n)===GH_AREA_MISSING_SOURCE.toLowerCase())return [];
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
  if(missing)content.push(item(GH_AREA_MISSING_SOURCE,"10",JSON.stringify(sourcesFor("geometry").map(s=>s.toLowerCase()).sort())));
  return xmlChunk(ghxVersionFields({...root,attrs:{...root.attrs,index:String(index)},children:archiveEntries(root)
    .map(n=>n===container?{...container,children:content}:n)})).replace(/\r/g,"&#13;");
}
