import type { PinValue } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

const stockStreamGuids = new Set([
  "3cadddef-1e2b-4c09-9390-0e8f78f7609f", // Merge
  "c9785b8e-2f30-4f90-8ee3-cca710f82402", // Entwine
]);
export const isStockStreamGuid = (guid: string) => stockStreamGuids.has(guid);
interface StreamArchive {
  root: ArchiveNode;
  inputs: Record<string, string>; // original port GUID -> graph pin
  outputs: Record<string, string>; // graph pin -> original port GUID
}
const label = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const entry = (node: ArchiveNode, name: string) => archiveEntries(node).find(x => label(x) === name);
export function readStockStreamArchive(value: PinValue | undefined): StreamArchive | undefined {
  if (value?.kind !== "String") return;
  try {
    const data = JSON.parse(value.value) as StreamArchive;
    if (isStockStreamGuid(entry(data.root, "guid")?.text.toLowerCase() ?? "") &&
        entry(data.root, "container") && data.inputs && data.outputs) return data;
  } catch { /* Not a stock stream archive. */ }
}

const withChildren = (node: ArchiveNode, children: ArchiveNode[]): ArchiveNode => ({...node, children});
const item = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({tag:"item", attrs:{name,type,...(index === undefined ? {} : {index:String(index)})},text,children:[]});
export function stockStreamXml(archive: StreamArchive, index: number, instance: string,
  position: readonly [number,number], portGuid: (original: string) => string,
  sourcesForPin: (pin: string) => string[]): string {
  const root = archive.root;
  const container = entry(root, "container")!;
  const contents = archiveEntries(container).map(node => {
    if (label(node) === "instanceguid") return {...node,text:instance};
    if (label(node) === "attributes") return withChildren(node, archiveEntries(node).map(field =>
      label(field) === "pivot" ? {...field, children:[], text:position.join(",")} : field));
    if (label(node) !== "parameterdata") return node;
    return withChildren(node, archiveEntries(node).map(port => {
      if (!["inputparam", "outputparam"].includes(label(port))) return port;
      const id = entry(port, "instanceguid");
      if (!id) return port;
      const contents = archiveEntries(port).map(field => field === id ? {...field,text:portGuid(id.text)} : field);
      const pin = archive.inputs[id.text];
      if (pin === undefined) return withChildren(port,contents);
      const sources = sourcesForPin(pin);
      return withChildren(port, [
        ...contents.filter(x => !["source", "sourcecount"].includes(label(x))),
        item("SourceCount","3",String(sources.length)),
        ...sources.map((source,i) => item("Source","9",source,i)),
      ]);
    }));
  });
  return xmlChunk({
    ...root, attrs:{...root.attrs,index:String(index)},
    children:archiveEntries(root).map(node => node === container ? withChildren(container,contents) : node),
  });
}
