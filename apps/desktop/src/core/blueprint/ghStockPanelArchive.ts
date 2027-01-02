import type { PinValue } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_PANEL_GUID = "59e0b89a-e487-49f8-bab8-b5bab16be14c";
const label = (node:ArchiveNode) => archiveLabel(node).toLowerCase();
const field = (node:ArchiveNode, name:string) => archiveEntries(node).find(x=>label(x)===name);
const item = (name:string,type:string,text:string,index?:number):ArchiveNode =>
  ({tag:"item",attrs:{name,type,...(index===undefined?{}:{index:String(index)})},text,children:[]});

export function readStockPanelArchive(value:PinValue|undefined) {
  if(value?.kind!=="String") return;
  try {
    const root:ArchiveNode=JSON.parse(value.value);
    const container=field(root,"container");
    if(container && field(root,"guid")?.text.toLowerCase()===GH_PANEL_GUID) return {root,container};
  } catch { /* Not a stock Panel archive. */ }
}

export function stockPanelXml(archive:NonNullable<ReturnType<typeof readStockPanelArchive>>,
  index:number,instance:string,text:PinValue|undefined,sources:string[],
  unresolvedCount:PinValue|undefined,unresolvedSources:PinValue|undefined,unresolvedConsumer:PinValue|undefined):string {
  const {root,container}=archive;
  const content=archiveEntries(container).flatMap(entry=>{
    switch(label(entry)){
      case "instanceguid": return [{...entry,text:instance}];
      case "usertext": case "source": case "sourcecount": case "tomounresolvedpanelconsumer": return [];
      default: return [entry];
    }
  });
  // The current text is authoritative, including an explicit empty value;
  // preserve nested typed PersistentData separately, never stringify it.
  if(text?.kind==="String") content.push(item("UserText","10",text.value));
  if (unresolvedConsumer?.kind === "Bool" && unresolvedConsumer.value)
    content.push(item("TomoUnresolvedPanelConsumer","1","true"));
  const gap = unresolvedCount?.kind === "Int" ? unresolvedCount.value : 0;
  let archivedSources: string[] = [];
  if (gap > 0 && unresolvedSources?.kind === "String") {
    try {
      const decoded: unknown = JSON.parse(unresolvedSources.value);
      if (Array.isArray(decoded)) archivedSources = decoded.filter((v): v is string => typeof v === "string");
    } catch { /* No serialized source GUID. */ }
  }
  const rows=[...sources,...archivedSources.slice(0,gap)];
  content.push(item("SourceCount","3",String(Math.max(rows.length,sources.length+gap))));
  content.push(...rows.map((source,i)=>item("Source","9",source,i)));
  return xmlChunk({...root,attrs:{...root.attrs,index:String(index)},children:archiveEntries(root)
    .map(x=>x===container?{...container,children:content}:x)})
    // XML parsers normalize literal CR/CRLF before parsing text.
    .replace(/\r/g,"&#13;");
}

/** New native readout exports as the genuine stock Panel object. */
export function freshStockPanelArchive(instance:string,label="Panel"){
  const container:ArchiveNode={tag:"chunk",attrs:{name:"Container"},text:"",children:[
    item("InstanceGuid","9",instance),item("Name","10","Panel"),item("NickName","10",label),
    {tag:"chunk",attrs:{name:"PanelProperties"},text:"",children:[item("Multiline","1","false"),item("DrawPaths","1","true")]},
  ]};
  const root:ArchiveNode={tag:"chunk",attrs:{name:"Object"},text:"",children:[item("GUID","9",GH_PANEL_GUID),item("Name","10","Panel"),container]};
  return {root,container};
}
