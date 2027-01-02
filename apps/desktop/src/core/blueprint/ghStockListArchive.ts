import type { PinValue } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_SHORTEST_LIST_GUID = "5a13ec19-e4e9-43da-bf65-f93025fa87ca";
export const GH_REPEAT_DATA_GUID = "c40dc145-9e36-4a69-ac1a-6d825c654993";
type Direction = "in" | "out";
export const GH_STOCK_VECTOR_GUID = "16ef3e75-e315-4899-b531-d3166b42dac9";
export const GH_DIVIDE_CURVE_GUID = "2162e72e-72fc-4bf8-9459-d4d82fa8aa14";
type Flavor = "shortest" | "repeat" | "vector" | "divide";
const key = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const find = (node: ArchiveNode, name: string) => archiveEntries(node).find(child => key(child) === name);
const isIndex = (value: string | undefined) => /^(0|[1-9]\d*)$/.test(value ?? "");
const uuid = /^[\da-f]{8}(?:-[\da-f]{4}){3}-[\da-f]{12}$/i;
function normalizedGuid(text: string) {
  text = text.trim().toLowerCase();
  const value = text.startsWith("{") && text.endsWith("}") ? text.slice(1, -1) : text;
  return uuid.test(value) ? value : undefined;
}
const guid = (node: ArchiveNode, name: string) => normalizedGuid(find(node, name)?.text ?? "");

interface Port {
  node: ArchiveNode;
  direction: Direction;
  index: number;
  pin: string;
  instance: string | undefined;
}

function pinAt(flavor: Flavor, direction: Direction, index: number): string {
  if (flavor === "shortest") return ["list_a", "list_b", "list_c"][index] ?? `${direction}_${index}`;
  if (flavor === "divide") return (direction === "in" ? ["curve", "count", "gh_divide_kinks"]
    : ["points", "gh_divide_tangents", "gh_divide_parameters"])[index] ?? `${direction}_${index}`;
  return (direction === "in" ? ["data", "length"] : ["data"])[index] ?? `${direction}_${index}`;
}

export function inspectStockListArchive(root: ArchiveNode) {
  const component = guid(root, "guid");
  const flavor = component === GH_SHORTEST_LIST_GUID ? "shortest" : component === GH_REPEAT_DATA_GUID ? "repeat"
    : component === GH_STOCK_VECTOR_GUID ? "vector" : component === GH_DIVIDE_CURVE_GUID ? "divide" : undefined;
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
  const sources = flavor === "vector" ? archiveEntries(container).flatMap(node => {
    const source = key(node) === "source" && normalizedGuid(node.text);
    return source ? [source] : [];
  }) : [];
  return { root, container, section, ports, instance, flavor, sources };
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
  if (archive.flavor === "vector") return stockListInstanceGuid(archive, id, makeGuid);
  const port = archive.ports.find(port => port.direction === direction && port.pin === pin);
  // Retain real identities for the imported instance, not for an editor copy of it.
  return archive.instance === id.toLowerCase() && port?.instance
    ? port.instance : makeGuid(`stock-list:${id}:${direction}:${port?.index ?? pin}`);
}

export const stockListInstanceGuid = (archive: StockListArchive, id: string, makeGuid: (seed: string) => string) =>
  archive.instance === id.toLowerCase() ? archive.instance : makeGuid(`node:${id}`);

const stockVectorWireState = (wires: readonly { from_node: string; from_pin: string }[]) =>
  JSON.stringify(wires.map(w => [w.from_node, w.from_pin]));

export function stockVectorSourceReceipt(archive: StockListArchive, resolved: ReadonlySet<string>,
  wires: Parameters<typeof stockVectorWireState>[0]): string | undefined {
  const missing = archive.sources.flatMap((source, index) => resolved.has(source) ? [] : [[index, source]]);
  if (missing.length) return JSON.stringify({ missing, wires: stockVectorWireState(wires) });
}

export function stockVectorSources(sources: string[], wires: Parameters<typeof stockVectorWireState>[0],
  receipt: PinValue | undefined): string[] {
  if (receipt?.kind !== "String") return sources;
  try {
    const saved = JSON.parse(receipt.value);
    if (saved?.wires !== stockVectorWireState(wires) || !Array.isArray(saved.missing)) return sources;
    const all = [...sources];
    for (const pair of saved.missing) {
      if (!Array.isArray(pair) || !Number.isSafeInteger(pair[0]) || typeof pair[1] !== "string") continue;
      const source = normalizedGuid(pair[1]);
      if (source) all.splice(pair[0], 0, source);
    }
    return all;
  } catch { return sources; }
}

const item = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({ tag: "item", attrs: { name, type, ...(index === undefined ? {} : { index: String(index) }) }, text, children: [] });

const chunk = (tag: string, children: ArchiveNode[], index?: string): ArchiveNode =>
  ({ tag, attrs: index === undefined ? {} : { index }, text: "", children });
const sourceFields = (sources: string[]) => [
  item("SourceCount", "3", String(sources.length)),
  ...sources.map((source, i) => item("Source", "9", source, i)),
];
const isSourceField = (field: ArchiveNode) => ["source", "sourcecount"].includes(key(field));

function dividePortContents(node: ArchiveNode, pin: string, params: Record<string, PinValue> | undefined) {
  const fields = archiveEntries(node).filter(child => key(child) !== "instanceguid" && !isSourceField(child));
  const param = params?.[pin];
  const value = pin === "count" && param?.kind === "Int" && Number.isInteger(param.value) &&
    param.value > 0 && param.value <= 2147483647 ? param.value
    : pin === "gh_divide_kinks" && param?.kind === "Bool" ? param.value : undefined;
  if (value === undefined) return fields;
  const name = typeof value === "number" ? "number" : "boolean";
  const datum = item(name, name === "number" ? "3" : "1", String(value));
  const tree = fields.find(field => key(field) === "persistentdata");
  if (!tree) return [...fields, chunk("PersistentData", [
    item("Count", "3", "1"), chunk("Branch", [
      item("Count", "3", "1"), item("Path", "10", "{0}"), chunk("Item", [datum], "0"),
    ], "0"),
  ])];
  const branches = archiveEntries(tree).filter(field => key(field) === "branch");
  const leaves = branches.length === 1 ? archiveEntries(branches[0]).filter(field => key(field) === "item") : [];
  const original = leaves.length === 1 ? archiveEntries(leaves[0]) : [];
  if (original.length !== 1 || key(original[0]) !== name ||
    (name === "number" ? Number(original[0].text) === value
      : original[0].text.toLowerCase() === datum.text)) return fields;
  const update = (field: ArchiveNode): ArchiveNode => field === original[0] ? { ...field, text: datum.text }
    : { ...field, children: field.children.map(update) };
  return fields.map(field => field === tree ? update(field) : field);
}

const xy = (node: ArchiveNode | undefined) => {
  const parts = node?.children.length ? ["x", "y"].map(axis => node.children.find(c => key(c) === axis)?.text)
    : node?.text.split(",").slice(0, 2);
  return parts?.length === 2 && parts.every(v => v !== undefined && v.trim() !== "" && Number.isFinite(Number(v)))
    ? parts.map(Number) : undefined;
};

export function stockListArchiveXml(
  archive: StockListArchive, objectIndex: number, instance: string, position: readonly [number, number],
  portGuid: (direction: Direction, pin: string) => string, sourcesFor: (pin: string) => string[],
  divideParams?: Record<string, PinValue>,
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
      ...(port.direction === "in" ? dividePortContents(node, port.pin, divideParams)
        : archiveEntries(node).filter(child => key(child) !== "instanceguid" && !isSourceField(child))),
      item("InstanceGuid", "9", portGuid(port.direction, port.pin)),
      ...sourceFields(sources),
    ] };
  };
  const children = archiveEntries(container).filter(child => archive.flavor !== "vector" || !isSourceField(child)).map(child => {
    if (key(child) === "instanceguid") return { ...child, text: instance };
    if (section !== container && child === section)
      return { ...child, children: archiveEntries(child).map(rewritePort) };
    return section === container ? rewritePort(child) : child;
  });
  // A stock Vector parameter's Container is both its input and its output.
  if (archive.flavor === "vector") children.push(...sourceFields(sourcesFor("vec")));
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
