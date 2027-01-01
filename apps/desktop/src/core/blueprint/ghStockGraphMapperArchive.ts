import type { PinValue } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_GRAPH_MAPPER_GUID = "bc984576-7aa6-491f-a91d-e444c33675a7";
const label=(node:ArchiveNode)=>archiveLabel(node).toLowerCase();
const find=(node:ArchiveNode,name:string)=>archiveEntries(node).find(c=>label(c)===name);

export function readStockGraphMapperArchive(value:PinValue|undefined) {
  if(value?.kind!=="String") return;
  try {
    const root:ArchiveNode=JSON.parse(value.value);
    const container=find(root,"container");
    if(container&&find(root,"guid")?.text.toLowerCase()===GH_GRAPH_MAPPER_GUID) return {root,container};
  } catch { /* Not a stock Graph Mapper archive. */ }
}

const item=(name:string,type:string,text:string,index?:number):ArchiveNode=>({
  tag:"Item",attrs:{name,type,...(index===undefined?{}:{index:String(index)})},text,children:[],
});
export function stockGraphMapperXml(archive:NonNullable<ReturnType<typeof readStockGraphMapperArchive>>,
  index:number,instance:string,position: readonly [number,number],sources:string[]):string {
  const {root,container}=archive;
  // Graph Mapper is a single standalone socket. Only its outer connection
  // rows are regenerated. LocalGraph/Domain/Graph and any indexed grip
  // or equation data stay authored; this does not evaluate the function.
  const content=archiveEntries(container)
    .filter(n=>!["source","sourcecount"].includes(label(n)))
    .map(n=>{
      if(label(n)==="instanceguid") return {...n,text:instance};
      if(label(n)==="attributes") return {...n,children:archiveEntries(n).map(field =>
        label(field)==="pivot" ? {...field,children:[],text:position.join(",")} : field)};
      return n;
    });
  content.push(item("SourceCount","3",String(sources.length)));
  content.push(...sources.map((source,i)=>item("Source","9",source,i)));
  return xmlChunk({...root,attrs:{...root.attrs,index:String(index)},children:archiveEntries(root)
    .map(n=>n===container?{...n,children:content}:n)}).replace(/\r/g,"&#13;");
}
