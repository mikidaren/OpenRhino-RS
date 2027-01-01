import type { NodeInstance, PinValue, Wire } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_NEGATIVE_GUID = "a3371040-e552-4bc8-b0ff-10a840258e88";
export const MISSING_NEGATIVE_INPUT = "TomoMissingStockNegativeInput";
const key = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const entry = (node: ArchiveNode, name: string) => archiveEntries(node).find(child => key(child) === name);
const item = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({ tag: "item", attrs: { name, type, ...(index === undefined ? {} : { index: String(index) }) }, children: [], text });
const chunk = (name: string, children: ArchiveNode[], index?: number): ArchiveNode =>
  ({ tag: "chunk", attrs: { name, ...(index === undefined ? {} : { index: String(index) }) }, children, text: "" });

export function isNegativeScalar(value: PinValue | undefined): value is Extract<PinValue, { kind: "Float" | "Int" }> {
  return value?.kind === "Float" ? Number.isFinite(value.value) : value?.kind === "Int" && Number.isSafeInteger(value.value);
}

export function stockNegativeExport(node: NodeInstance, inputs: readonly Wire[], outputs: readonly Wire[]) {
  const saved = node.params.gh_stock_negative_original;
  if (saved?.kind !== "String") return;
  if (node.kind !== "gh.unmapped" && (node.kind !== "math.mul" ||
    !isNegativeScalar(node.params.b) || node.params.b.value !== -1 ||
    inputs.some(w => w.to_pin !== "a") || outputs.some(w => w.from_pin !== "result") ||
    (node.params.a !== undefined && !isNegativeScalar(node.params.a)))) return;
  try {
    const root: ArchiveNode = JSON.parse(saved.value);
    const container = entry(root, "container");
    if (container && entry(root, "guid")?.text.toLowerCase() === GH_NEGATIVE_GUID) return { root, container };
  } catch { /* Not a stock Negative archive. */ }
}

export function stockNegativePin(index: number, output: boolean): string {
  return index === 0 ? (output ? "result" : "a") : `${output ? "out" : "in"}_${index}`;
}

export const negativeSourceState = (inputs: readonly Wire[]) =>
  inputs.map(w => [w.from_node, w.from_pin, w.to_pin]).map(row => JSON.stringify(row)).sort().join("\n");

export function stockNegativeXml(archive: NonNullable<ReturnType<typeof stockNegativeExport>>,
  index: number, instance: string, node: NodeInstance,
  inputs: readonly Wire[], portGuid: (pin: string, output: boolean) => string, sourcesFor: (pin: string) => string[]) {
  const { root, container } = archive;
  let inputCount = 0, outputCount = 0;
  const children = archiveEntries(container).flatMap(field => {
    const name = key(field);
    if (name === MISSING_NEGATIVE_INPUT.toLowerCase()) return [];
    if (name === "instanceguid") return [{ ...field, text: instance }];
    if (name === "attributes") return [{ ...field, children: archiveEntries(field).map(prop =>
      key(prop) === "pivot" ? { ...prop, children: [], text: node.position.join(",") } : prop) }];
    if (name !== "param_input" && name !== "param_output") return [field];
    const output = name === "param_output";
    const ordinal = output ? outputCount++ : inputCount++;
    const pin = stockNegativePin(/^\d+$/.test(field.attrs.index ?? "") ? Number(field.attrs.index) : ordinal, output);
    let fields = archiveEntries(field).filter(p => !["instanceguid", "source", "sourcecount"].includes(key(p)));
    const a = node.params.a, initial = node.params.gh_stock_negative_literal;
    if (node.kind === "math.mul" && pin === "a" && isNegativeScalar(a) &&
        (!isNegativeScalar(initial) || a.value !== initial.value)) {
      fields = fields.filter(p => key(p) !== "persistentdata");
      fields.push(chunk("PersistentData", [item("Count", "3", "1"),
        chunk("Branch", [item("Count", "3", "1"), item("Path", "10", "{0}"),
          chunk("Item", [item("number", "6", Object.is(a.value, -0) ? "-0" : String(a.value))], 0)], 0)]));
    }
    const sources = output ? [] : sourcesFor(pin);
    return [{ ...field, children: [...fields, item("InstanceGuid", "9", portGuid(pin, output)),
      item("SourceCount", "3", String(sources.length)), ...sources.map((source, i) => item("Source", "9", source, i))] }];
  });
  // An unresolvable source is not the same as a deleted live connection.
  // A new actual wire supersedes this marker on the next import.
  const missing = node.params.gh_stock_negative_missing;
  if (missing?.kind === "String" && missing.value === negativeSourceState(inputs))
    children.push(item(MISSING_NEGATIVE_INPUT, "10", JSON.stringify(sourcesFor("a").slice().sort())));
  return xmlChunk({ ...root, attrs: { ...root.attrs, index: String(index) },
    children: archiveEntries(root).map(field => field === container ? { ...container, children } : field) });
}
