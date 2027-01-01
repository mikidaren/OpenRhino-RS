import type { PinValue } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_PATH_MAPPER = "f9b89a46-bc5d-4f7a-9a6f-134f93ac3af9";
export const GH_GRAFT_TREE = "87e1d9ef-088b-4d30-9dda-8a7448a17329";
const label = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const entry = (node: ArchiveNode, name: string) => archiveEntries(node).find(x => label(x) === name);
const withChildren = (node: ArchiveNode, children: ArchiveNode[]): ArchiveNode => ({...node, children});
const sourceItem = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({tag:"item",attrs:{name,type,...(index===undefined?{}:{index:String(index)})},text,children:[]});

interface TreeArchive {
  root: ArchiveNode;
  container: ArchiveNode;
  standalone: boolean;
  outputGuid?: string;
}
export function readStockTreeArchive(value: PinValue | undefined): TreeArchive | undefined {
  if (value?.kind !== "String") return;
  try {
    const root: ArchiveNode = JSON.parse(value.value);
    const guid = entry(root,"guid")?.text.toLowerCase();
    const container = entry(root,"container");
    if (!container) return;
    if (guid === GH_PATH_MAPPER) return {root,container,standalone:true};
    if (guid !== GH_GRAFT_TREE) return;
    const output = entry(container,"param_output");
    const outputGuid = output && entry(output,"instanceguid")?.text;
    if (outputGuid && entry(container,"param_input")) return {root,container,standalone:false,outputGuid};
  } catch { /* Not a stock tree archive. */ }
}

export function stockTreeXml(archive: TreeArchive, index: number, instance: string,
  portGuid: (original: string) => string, sources: string[]): string {
  const {root,container,standalone}=archive;
  const withSources = (entries: ArchiveNode[]) => [
    ...entries.filter(x => !["source","sourcecount"].includes(label(x))),
    sourceItem("SourceCount","3",String(sources.length)),
    ...sources.map((src,i)=>sourceItem("Source","9",src,i)),
  ];
  const contents = archiveEntries(container).map(node => {
    const key = label(node);
    if (key === "instanceguid") return {...node,text:instance};
    if (standalone || (key !== "param_input" && key !== "param_output")) return node;
    const fields = archiveEntries(node).map(field => label(field) === "instanceguid"
      ? {...field,text:portGuid(field.text)} : field);
    return withChildren(node,key === "param_input" ? withSources(fields) : fields);
  });
  // Path Mapper is a standalone parameter. Only its container Source rows
  // are rewritten: the nested lexers/source rows are lexical rules, not wires.
  return xmlChunk({...root,attrs:{...root.attrs,index:String(index)},children:archiveEntries(root)
    .map(node => node === container ? withChildren(node,standalone?withSources(contents):contents) : node)});
}
