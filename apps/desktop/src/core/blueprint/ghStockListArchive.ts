import type { PinValue } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_SHORTEST_LIST_GUID = "5a13ec19-e4e9-43da-bf65-f93025fa87ca";
export const GH_REPEAT_DATA_GUID = "c40dc145-9e36-4a69-ac1a-6d825c654993";
type Direction = "in" | "out";
type Flavor = "shortest" | "repeat";
const key = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const find = (node: ArchiveNode, name: string) => archiveEntries(node).find(child => key(child) === name);
const isIndex = (value: string | undefined) => /^(0|[1-9]\d*)$/.test(value ?? "");
const uuid = /^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i;
function guid(node: ArchiveNode, name: string): string | undefined {
  const text = find(node, name)?.text.trim().toLowerCase();
  if (!text) return;
  const value = text.startsWith("{") && text.endsWith("}") ? text.slice(1, -1) : text;
  return uuid.test(value) ? value : undefined;
}

interface Port {
  node: ArchiveNode;
  direction: Direction;
  index: number;
  pin: string;
  instance: string | undefined;
}

function pinAt(flavor: Flavor, direction: Direction, index: number): string {
  if (flavor === "shortest") return ["list_a", "list_b", "list_c"][index] ?? `${direction}_${index}`;
  return (direction === "in" ? ["data", "length"] : ["data"])[index] ?? `${direction}_${index}`;
}

export function inspectStockListArchive(root: ArchiveNode) {
  const component = guid(root, "guid");
  const flavor = component === GH_SHORTEST_LIST_GUID ? "shortest" : component === GH_REPEAT_DATA_GUID ? "repeat" : undefined;
  if (!flavor) return;
  const container = find(root, "container");
  if (!container) return;
  const section = flavor === "shortest" ? find(container, "parameterdata") : container;
  if (!section) return;
  const ports: Port[] = [];
  let ins = 0, outs = 0;
  for (const node of archiveEntries(section)) {
    const tag = key(node);
    const direction = tag === "param_input" || tag === "inputparam" ? "in"
      : tag === "param_output" || tag === "outputparam" ? "out" : undefined;
    if (!direction) continue;
    const ordinal = direction === "in" ? ins++ : outs++;
    const index = isIndex(node.attrs.index) ? Number(node.attrs.index) : ordinal;
    ports.push({ node, direction, index, pin: pinAt(flavor, direction, index), instance: guid(node, "instanceguid") });
  }
  const instance = guid(container, "instanceguid");
  return { root, container, section, ports, instance };
}

export type StockListArchive = NonNullable<ReturnType<typeof inspectStockListArchive>>;

export function readStockListArchive(value: PinValue | undefined) {
  if (value?.kind !== "String") return;
  try { return inspectStockListArchive(JSON.parse(value.value)); }
  catch { /* Not a stock list archive. */ }
}

export const stockListPin = (archive: StockListArchive, direction: Direction, index: number) =>
  archive.ports.find(port => port.direction === direction && port.index === index)?.pin;

export function stockListPortGuid(archive: StockListArchive, id: string, direction: Direction, pin: string,
  makeGuid: (seed: string) => string): string {
  const port = archive.ports.find(port => port.direction === direction && port.pin === pin);
  // Retain real identities for the imported instance, not for an editor copy of it.
  return archive.instance === id.toLowerCase() && port?.instance
    ? port.instance : makeGuid(`stock-list:${id}:${direction}:${port?.index ?? pin}`);
}

const item = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({ tag: "item", attrs: { name, type, ...(index === undefined ? {} : { index: String(index) }) }, text, children: [] });

const xy = (node: ArchiveNode | undefined) => {
  const parts = node?.children.length ? ["x", "y"].map(axis => node.children.find(c => key(c) === axis)?.text)
    : node?.text.split(",").slice(0, 2);
  return parts?.length === 2 && parts.every(v => v !== undefined && v.trim() !== "" && Number.isFinite(Number(v)))
    ? parts.map(Number) : undefined;
};

export function stockListArchiveXml(
  archive: StockListArchive, objectIndex: number, instance: string, position: readonly [number, number],
  portGuid: (direction: Direction, pin: string) => string, sourcesFor: (pin: string) => string[],
): string {
  const { root, container, section, ports } = archive;
  const attributes = find(container, "attributes");
  const origin = attributes && (xy(find(attributes, "bounds")) ?? xy(find(attributes, "pivot")));
  const delta = origin ? [position[0] - origin[0], position[1] - origin[1]] : [0, 0];
  const byNode = new Map(ports.map(port => [port.node, port]));
  const rewritePort = (node: ArchiveNode) => {
    const port = byNode.get(node);
    if (!port) return node;
    const sources = port.direction === "in" ? sourcesFor(port.pin) : [];
    return { ...node, children: [
      ...archiveEntries(node).filter(child => !["instanceguid", "source", "sourcecount"].includes(key(child))),
      item("InstanceGuid", "9", portGuid(port.direction, port.pin)),
      item("SourceCount", "3", String(sources.length)),
      ...sources.map((source, i) => item("Source", "9", source, i)),
    ] };
  };
  const children = archiveEntries(container).map(child => {
    if (key(child) === "instanceguid") return { ...child, text: instance };
    if (section !== container && child === section)
      return { ...child, children: archiveEntries(child).map(rewritePort) };
    return section === container ? rewritePort(child) : child;
  });
  // Translate the authored layout together, leaving Pivot/Bounds and port offsets
  // unchanged when the user has not moved the node.
  const translate = (node: ArchiveNode): ArchiveNode => {
    if (node.tag.toLowerCase() === "item" && ["pivot", "bounds"].includes(key(node))) {
      const from = xy(node);
      if (from) {
        const values = from.map((value, i) => String(value + delta[i]));
        return node.children.length ? { ...node, children: node.children.map(child => {
          const index = ["x", "y"].indexOf(key(child));
          return index < 0 ? child : { ...child, text: values[index] };
        }) } : { ...node, text: [...values, ...node.text.split(",").slice(2)].join(",") };
      }
    }
    return node.children.length ? { ...node, children: node.children.map(translate) } : node;
  };
  const archived = { ...root, attrs: { ...root.attrs, index: String(objectIndex) },
    children: archiveEntries(root).map(child => child === container ? { ...child, children } : child) };
  return xmlChunk(delta.some(Boolean) ? translate(archived) : archived).replace(/\r/g, "&#13;");
}
