import type { PinValue, Wire } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_DIVIDE_DOMAIN2_GUID = "75ac008b-1bc2-4edd-b967-667d628b9d24";
type Direction = "in" | "out";
const pins = { in: ["domain", "u_count", "v_count"], out: ["segments"] } as const;
const key = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const find = (node: ArchiveNode, name: string) => archiveEntries(node).find(child => key(child) === name);
const uuid = /^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/;
function guid(raw = "") {
  const text = raw.trim().toLowerCase();
  const value = text.startsWith("{") && text.endsWith("}") ? text.slice(1, -1) : text;
  return uuid.test(value) ? value : undefined;
}

export function inspectStockDivideDomain2(root: ArchiveNode) {
  const container = find(root, "container");
  if (guid(find(root, "guid")?.text) !== GH_DIVIDE_DOMAIN2_GUID || !container) return;
  const count = { in: 0, out: 0 };
  const ports = archiveEntries(container).flatMap(node => {
    const dir: Direction | undefined = key(node) === "param_input" ? "in" : key(node) === "param_output" ? "out" : undefined;
    if (!dir) return [];
    const ordinal = count[dir]++;
    const index = /^(0|[1-9]\d*)$/.test(node.attrs.index ?? "") ? Number(node.attrs.index) : ordinal;
    const pin = pins[dir][index];
    return pin ? [{ node, dir, index, pin, instance: guid(find(node, "instanceguid")?.text) }] : [];
  });
  return { root, container, ports, instance: guid(find(container, "instanceguid")?.text) };
}
export type StockDivideDomain2 = NonNullable<ReturnType<typeof inspectStockDivideDomain2>>;

export function readStockDivideDomain2(value: PinValue | undefined) {
  if (value?.kind !== "String") return;
  try { return inspectStockDivideDomain2(JSON.parse(value.value)); }
  catch { /* Not a Divide Domain² archive. */ }
}

export const stockDivideDomain2Pin = (archive: StockDivideDomain2, dir: Direction, index: number) =>
  archive.ports.find(port => port.dir === dir && port.index === index)?.pin;

export const stockDivideDomain2Instance = (archive: StockDivideDomain2, id: string, makeGuid: (seed: string) => string) =>
  archive.instance === id.toLowerCase() ? archive.instance : makeGuid(`node:${id}`);

export function stockDivideDomain2PortGuid(archive: StockDivideDomain2, id: string, dir: Direction, pin: string,
  makeGuid: (seed: string) => string) {
  const port = archive.ports.find(port => port.dir === dir && port.pin === pin);
  return archive.instance === id.toLowerCase() && port?.instance ? port.instance : makeGuid(`stock-divide-domain2:${id}:${dir}:${pin}`);
}

export const stockDivideDomain2WireKey = (wire: Pick<Wire, "from_node" | "from_pin" | "to_pin">) =>
  JSON.stringify([wire.from_node, wire.from_pin, wire.to_pin]);

export function stockDivideDomain2Source(value: PinValue | undefined, wire: Wire) {
  if (value?.kind !== "String") return;
  try {
    const addresses = JSON.parse(value.value), address = addresses?.[stockDivideDomain2WireKey(wire)];
    return typeof address === "string" ? guid(address) : undefined;
  } catch { /* No source receipt for this edge. */ }
}

const item = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({ tag: "item", attrs: { name, type, ...(index === undefined ? {} : { index: String(index) }) }, text, children: [] });

const xy = (node: ArchiveNode | undefined) => {
  const values = node?.children.length ? ["x", "y"].map(axis => node.children.find(c => key(c) === axis)?.text)
    : node?.text.split(",").slice(0, 2);
  return values?.length === 2 && values.every(v => v?.trim() && Number.isFinite(Number(v))) ? values.map(Number) : undefined;
};

export function stockDivideDomain2Xml(archive: StockDivideDomain2, index: number, instance: string,
  position: readonly [number, number], portGuid: (dir: Direction, pin: string) => string, sourcesFor: (pin: string) => string[]) {
  const { root, container, ports } = archive;
  const byNode = new Map(ports.map(port => [port.node, port]));
  const attributes = find(container, "attributes");
  const origin = attributes && (xy(find(attributes, "bounds")) ?? xy(find(attributes, "pivot")));
  const offset = origin ? [position[0] - origin[0], position[1] - origin[1]] : [0, 0];

  const children = archiveEntries(container).map(node => {
    if (key(node) === "instanceguid") return { ...node, text: instance };
    const port = byNode.get(node);
    if (!port) return node;
    const sources = port.dir === "in" ? sourcesFor(port.pin) : [];
    return { ...node, children: [
      ...archiveEntries(node).filter(field => !["instanceguid", "source", "sourcecount"].includes(key(field))),
      item("InstanceGuid", "9", portGuid(port.dir, port.pin)),
      item("SourceCount", "3", String(sources.length)),
      ...sources.map((source, i) => item("Source", "9", source, i)),
    ] };
  });
  const shift = (node: ArchiveNode): ArchiveNode => {
    const pos = node.tag.toLowerCase() === "item" && ["pivot", "bounds"].includes(key(node)) && xy(node);
    if (pos) {
      const moved = pos.map((v, i) => String(v + offset[i]));
      return node.children.length ? { ...node, children: node.children.map(child => {
        const i = ["x", "y"].indexOf(key(child));
        return i < 0 ? child : { ...child, text: moved[i] };
      }) } : { ...node, text: [...moved, ...node.text.split(",").slice(2)].join(",") };
    }
    return node.children.length ? { ...node, children: node.children.map(shift) } : node;
  };
  const output = { ...root, attrs: { ...root.attrs, index: String(index) },
    children: archiveEntries(root).map(node => node === container ? { ...container, children } : node) };
  return xmlChunk(offset.some(Boolean) ? shift(output) : output).replace(/\r/g, "&#13;");
}
