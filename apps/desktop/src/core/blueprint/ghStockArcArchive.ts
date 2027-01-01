import type { PinValue } from "../../types/blueprint";
import { GH_ARC_GUID } from "./ghStockArc";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const STOCK_ARC_ARCHIVE_MARKER = "TomoOpaqueStockArc";
export const STOCK_ARC_MISSING_MARKER = "TomoOpaqueStockArcMissingInputs";
export const stockArcMissingInputs = (value: string | undefined) =>
  (value ?? "").split(",").filter(pin => inputPins.includes(pin));
const inputPins = ["plane", "radius", "gh_arc_angle"];
const outputPins = ["curve", "gh_arc_length"];
const key = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const entry = (node: ArchiveNode, name: string) => archiveEntries(node).find(x => key(x) === name);
const field = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({ tag: "item", attrs: { name, type, ...(index === undefined ? {} : {index:String(index)}) }, children: [], text });

export function readStockArcArchive(value: PinValue | undefined): ArchiveNode | undefined {
  if (value?.kind !== "String") return;
  try {
    const root = JSON.parse(value.value) as ArchiveNode;
    if (entry(root, "guid")?.text.toLowerCase() === GH_ARC_GUID && entry(root, "container")) return root;
  } catch { /* Invalid archive metadata. */ }
}

export function stockArcArchiveXml(root: ArchiveNode, index: number, instance: string,
  position: readonly [number, number], portGuid: (pin: string, direction: "in" | "out") => string,
  sourcesForPin: (pin: string) => string[], missing: string[]): string {
  const container = entry(root, "container")!;
  let inputs = 0, outputs = 0;
  const children = archiveEntries(container).flatMap(node => {
    const label = key(node);
    if ([STOCK_ARC_ARCHIVE_MARKER, STOCK_ARC_MISSING_MARKER].some(marker => label === marker.toLowerCase())) return [];
    if (label === "instanceguid") return [{ ...node, text: instance }];
    if (label === "attributes") return [{ ...node, children: archiveEntries(node).map(item =>
      key(item) === "pivot" ? { ...item, children: [], text: position.join(",") } : item) }];
    if (label !== "param_input" && label !== "param_output") return [node];
    const input = label === "param_input";
    const ordinal = input ? inputs++ : outputs++;
    const slot = /^\d+$/.test(node.attrs.index ?? "") ? Number(node.attrs.index) : ordinal;
    const pin = (input ? inputPins : outputPins)[slot];
    if (!pin) return [node];
    const contents = archiveEntries(node).filter(item => !["instanceguid", "source", "sourcecount"].includes(key(item)));
    contents.push(field("InstanceGuid", "9", portGuid(pin, input ? "in" : "out")));
    const sources = input ? sourcesForPin(pin) : [];
    contents.push(field("SourceCount", "3", String(sources.length)),
      ...sources.map((source, i) => field("Source", "9", source, i)));
    return [{ ...node, children: contents }];
  });
  // Omitted unresolved references are not equivalent to user-deleted live wires.
  // Do not reinstate the original edge; preserve that the authored input was missing.
  const stillMissing = missing.filter(pin => sourcesForPin(pin).length === 0);
  if (stillMissing.length) children.push(field(STOCK_ARC_MISSING_MARKER, "10", stillMissing.join(",")));
  return xmlChunk({ ...root, attrs: { ...root.attrs, index: String(index) },
    children: archiveEntries(root).map(node => node === container ? {
      ...container, children: [...children, field(STOCK_ARC_ARCHIVE_MARKER, "10", "1")],
    } : node) });
}
