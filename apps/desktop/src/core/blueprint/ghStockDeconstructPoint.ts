import type { PinValue, Wire } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";
import { typedStockPoint } from "./ghStockPointArchive";

export const GH_DECONSTRUCT_POINT_GUID = "9abae6b7-fa1d-448c-9209-4a8155345841";
export const DECONSTRUCT_POINT_MISSING = "TomoMissingDeconstructPointSources";
const key = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const field = (node: ArchiveNode, name: string) => archiveEntries(node).find(n=>key(n)===name);
const item = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({tag:"Item",attrs:{name,type,...(index===undefined?{}:{index:String(index)})},text,children:[]});
const chunk = (name: string, children: ArchiveNode[], index?: number): ArchiveNode =>
  ({tag:"chunk",attrs:{name,...(index===undefined?{}:{index:String(index)})},text:"",children});
const axes = ["x","y","z"] as const;
type Vec = Extract<PinValue,{kind:"Vec3"}>["value"];

function portDirection(node: ArchiveNode): "in" | "out" | undefined {
  const name = key(node);
  if (name==="param_input"||name==="inputparam") return "in";
  if (name==="param_output"||name==="outputparam") return "out";
}

export function deconstructPointPin(index: number, direction: "in" | "out"): string {
  return direction==="in" ? index===0 ? "vec" : `in_${index}` : axes[index]??`out_${index}`;
}

function slot(node: ArchiveNode, ordinal: number): number {
  return /^\d+$/.test(node.attrs.index??"") ? Number(node.attrs.index) : ordinal;
}

export function inspectStockDeconstructPoint(root: ArchiveNode) {
  const container = field(root,"container");
  if (!container || field(root,"guid")?.text.toLowerCase() !== GH_DECONSTRUCT_POINT_GUID) return;
  const portSection = field(container,"parameterdata")??container;
  const children = archiveEntries(portSection);
  const inputs = children.filter(node=>portDirection(node)==="in");
  const outputs = children.filter(node=>portDirection(node)==="out");
  const p = inputs.find((node,i)=>slot(node,i)===0);
  const sources = p ? archiveEntries(p).filter(n=>key(n)==="source").map(n=>n.text.toLowerCase()) : [];
  const count = p && field(p,"sourcecount")?.text.trim();
  const declared = count && /^\d+$/.test(count) ? Number(count) : sources.length;
  const missing = field(container,DECONSTRUCT_POINT_MISSING.toLowerCase())?.text === JSON.stringify([...sources].sort());
  const persistent = p && field(p,"persistentdata");
  const trees = p ? archiveEntries(p).filter(n=>key(n)==="persistentdata") : [];
  const branch = persistent && singleChild(persistent,"branch");
  const leaf = branch && singleChild(branch,"item");
  const datum = leaf && archiveEntries(leaf);
  const literal = trees.length===1 && datum?.length===1 ? typedStockPoint(datum[0]) : undefined;
  const canonical = inputs.length===1 && !!p && outputs.length===3 &&
    new Set(outputs.map((n,i)=>slot(n,i))).size===3 && outputs.every((n,i)=>slot(n,i)<3);
  return {root,container,portSection,p,outputs,canonical,literal,sources,declared,missing,persistent};
}

function singleChild(node: ArchiveNode, name: string): ArchiveNode | undefined {
  const entries = archiveEntries(node);
  const allowed = name === "branch" ? ["count","branch"] : ["count","path","item"];
  if (entries.some(n=>!allowed.includes(key(n)))) return;
  const matching = entries.filter(n=>key(n)===name);
  const counts = entries.filter(n=>key(n)==="count");
  if (matching.length===1 && (counts.length===0 || counts.length===1 && counts[0].text.trim()==="1")) return matching[0];
}

export function readStockDeconstructPoint(value: PinValue | undefined) {
  if (value?.kind !== "String") return;
  try { return inspectStockDeconstructPoint(JSON.parse(value.value)); }
  catch { /* Invalid or absent Grasshopper archive. */ }
}

export const deconstructPointSourceState = (wires: readonly Wire[]) =>
  JSON.stringify(wires.map(w=>[w.from_node,w.from_pin,w.to_pin]));

const equal = (a:Vec,b:Vec) => axes.every(k=>Object.is(a[k],b[k]));
const text = (value:number) => Object.is(value,-0) ? "-0" : String(value);
function persistentPoint(value:Vec, previous:ArchiveNode|undefined): ArchiveNode {
  const path = previous && singleChild(previous,"branch");
  const pathField = path && field(path,"path");
  return chunk("PersistentData",[item("Count","3","1"),chunk("Branch",[
    item("Count","3","1"),pathField??item("Path","10","{0}"),
    chunk("Item",[item("Coordinate","51",axes.map(axis=>text(value[axis])).join(","))],0),
  ],0)]);
}

export function stockDeconstructPointXml(archive: NonNullable<ReturnType<typeof inspectStockDeconstructPoint>>,
  index:number,instance:string,position:readonly [number,number],
  portGuid:(pin:string,direction:"in"|"out")=>string,
  sourcesFor:(pin:string)=>string[],missing:boolean,edited?:Vec):string {
  const {root,container,portSection} = archive;
  let inIndex=0,outIndex=0;
  const rewritten = (node:ArchiveNode) => {
    const direction = portDirection(node);
    if (!direction) return node;
    const pin = deconstructPointPin(slot(node,direction==="in"?inIndex++:outIndex++),direction);
    let fields = archiveEntries(node).filter(n=>!["instanceguid","source","sourcecount"].includes(key(n)));
    if (pin==="vec" && edited && (!archive.literal || !equal(edited,archive.literal))) {
      fields = fields.filter(n=>key(n)!=="persistentdata");
      fields.push(persistentPoint(edited,archive.persistent));
    }
    const sources = direction==="in" ? sourcesFor(pin) : [];
    return {...node,children:[...fields,item("InstanceGuid","9",portGuid(pin,direction)),
      item("SourceCount","3",String(sources.length)),...sources.map((value,i)=>item("Source","9",value,i))]};
  };
  const children = archiveEntries(container).flatMap(node=>{
    if (key(node)===DECONSTRUCT_POINT_MISSING.toLowerCase()) return [];
    if (key(node)==="instanceguid") return [{...node,text:instance}];
    if (key(node)==="attributes") return [{...node,children:archiveEntries(node).map(attr=>
      key(attr)==="pivot" ? {...attr,children:[],text:position.map(text).join(",")} : attr)}];
    if (portSection!==container && node===portSection)
      return [{...node,children:archiveEntries(node).map(rewritten)}];
    return [portSection===container ? rewritten(node) : node];
  });
  if (missing) children.push(item(DECONSTRUCT_POINT_MISSING,"10",JSON.stringify(sourcesFor("vec").map(s=>s.toLowerCase()).sort())));
  return xmlChunk({...root,attrs:{...root.attrs,index:String(index)},children:archiveEntries(root)
    .map(node=>node===container?{...container,children}:node)}).replace(/\r/g,"&#13;");
}
