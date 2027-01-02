import type { PinValue } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_CIRCLE_CNR_GUID = "d114323a-e6ee-4164-946b-e4ca0ce15efa";
const opaqueMarker = "TomoOpaqueStockCircleCnr";
type Direction = "in" | "out";
type Port = { node: ArchiveNode; dir: Direction; index: number; pin: string; instance: string | undefined };

const key = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const field = (node: ArchiveNode, name: string) => archiveEntries(node).find(child => key(child) === name);
const uuid = /^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i;
function guid(node: ArchiveNode, name: string): string | undefined {
  const text = field(node, name)?.text.trim().toLowerCase();
  if (!text) return;
  const value = text.startsWith("{") && text.endsWith("}") ? text.slice(1, -1) : text;
  return uuid.test(value) ? value : undefined;
}

export function inspectStockCircleCnr(root: ArchiveNode) {
  if (guid(root, "guid") !== GH_CIRCLE_CNR_GUID) return;
  const container = field(root, "container");
  if (!container) return;
  let inputs = 0, outputs = 0;
  const ports = archiveEntries(container).flatMap<Port>(node => {
    const label = key(node);
    const dir = label === "param_input" ? "in" : label === "param_output" ? "out" : undefined;
    if (!dir) return [];
    const ordinal = dir === "in" ? inputs++ : outputs++;
    const index = /^(0|[1-9]\d*)$/.test(node.attrs.index ?? "") ? Number(node.attrs.index) : ordinal;
    const pin = (dir === "in" ? ["center", "normal", "radius", "segments"] : ["curve"])[index] ?? `${dir}_${index}`;
    return [{ node, dir, index, pin, instance: guid(node, "instanceguid") }];
  });
  return { root, container, ports, instance: guid(container, "instanceguid"),
    opaque: field(container, opaqueMarker.toLowerCase())?.text === "1" };
}

export type StockCircleCnrArchive = NonNullable<ReturnType<typeof inspectStockCircleCnr>>;
export function readStockCircleCnr(value: PinValue | undefined) {
  if (value?.kind !== "String") return;
  try { return inspectStockCircleCnr(JSON.parse(value.value)); }
  catch { /* Not a stock Circle CNR archive. */ }
}
export const stockCircleCnrPin = (archive: StockCircleCnrArchive, direction: Direction, index: number) =>
  archive.ports.find(port => port.dir === direction && port.index === index)?.pin;

const numericFields = (node: ArchiveNode) => node.children.length
  ? ["x", "y", "z"].map(axis => node.children.find(child => key(child) === axis)?.text ?? "")
  : node.text.split(",");

// The existing native Circle represents only XY. Do not interpret a connected
// Normal as its stored default, or assume XY for an unknown/branched literal.
export function stockCircleCnrHasFixedXy(archive: StockCircleCnrArchive): boolean {
  const normal = archive.ports.find(port => port.dir === "in" && port.index === 1)?.node;
  if (archive.opaque || !normal || field(normal, "source") || Number(field(normal, "sourcecount")?.text ?? 0) > 0) return false;
  const tree = field(normal, "persistentdata");
  const branches = tree && archiveEntries(tree).filter(n => key(n) === "branch");
  const leaves = branches?.length === 1 ? archiveEntries(branches[0]).filter(n => key(n) === "item") : [];
  const vector = leaves.length === 1 ? field(leaves[0], "vector") : undefined;
  if (!vector || (vector.attrs.type_code ?? vector.attrs.type) !== "51") return false;
  const xyz = numericFields(vector);
  if (xyz.length !== 3 || xyz.some(n => !n.trim() || !Number.isFinite(Number(n)))) return false;
  const [x, y, z] = xyz.map(Number);
  return x === 0 && y === 0 && z > 0;
}

export function stockCircleCnrPortGuid(archive: StockCircleCnrArchive, id: string, dir: Direction, pin: string,
  makeGuid: (seed: string) => string): string {
  const slot = archive.ports.find(port => port.dir === dir && port.pin === pin);
  return archive.instance === id.toLowerCase() && slot?.instance
    ? slot.instance : makeGuid(`stock-circle-cnr:${id}:${dir}:${slot?.index ?? pin}`);
}

const item = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({ tag: "item", attrs: { name, type, ...(index === undefined ? {} : { index: String(index) }) }, text, children: [] });

function xy(node: ArchiveNode | undefined) {
  const fields = node && numericFields(node).slice(0, 2);
  return fields?.length === 2 && fields.every(v => v.trim() && Number.isFinite(Number(v))) ? fields.map(Number) : undefined;
}

export function stockCircleCnrXml(archive: StockCircleCnrArchive, index: number, instance: string,
  position: readonly [number, number], portGuid: (dir: Direction, pin: string) => string,
  sourcesFor: (pin: string) => string[]): string {
  const { root, container, ports } = archive;
  const byNode = new Map(ports.map(port => [port.node, port]));
  const attributes = field(container, "attributes");
  const origin = attributes && (xy(field(attributes, "bounds")) ?? xy(field(attributes, "pivot")));
  const delta = origin ? [position[0] - origin[0], position[1] - origin[1]] : [0, 0];
  const children = archiveEntries(container).filter(child => key(child) !== opaqueMarker.toLowerCase()).map(child => {
    if (key(child) === "instanceguid") return { ...child, text: instance };
    const port = byNode.get(child);
    if (!port) return child;
    const sources = port.dir === "in" ? sourcesFor(port.pin) : [];
    return { ...child, children: [
      ...archiveEntries(child).filter(n => !["instanceguid", "source", "sourcecount"].includes(key(n))),
      item("InstanceGuid", "9", portGuid(port.dir, port.pin)),
      item("SourceCount", "3", String(sources.length)),
      ...sources.map((source, i) => item("Source", "9", source, i)),
    ] };
  });
  const translate = (node: ArchiveNode): ArchiveNode => {
    const from = node.tag.toLowerCase() === "item" && ["bounds", "pivot"].includes(key(node)) && xy(node);
    if (from) {
      const values = from.map((value, i) => String(value + delta[i]));
      return node.children.length ? { ...node, children: node.children.map(child => {
        const i = ["x", "y"].indexOf(key(child));
        return i < 0 ? child : { ...child, text: values[i] };
      }) } : { ...node, text: [...values, ...node.text.split(",").slice(2)].join(",") };
    }
    return node.children.length ? { ...node, children: node.children.map(translate) } : node;
  };
  children.push(item(opaqueMarker, "10", "1"));
  const archived = { ...root, attrs: { ...root.attrs, index: String(index) },
    children: archiveEntries(root).map(child => child === container ? { ...child, children } : child) };
  return xmlChunk(delta.some(Boolean) ? translate(archived) : archived).replace(/\r/g, "&#13;");
}
