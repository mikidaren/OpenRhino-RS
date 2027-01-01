import type { PinValue } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_STOCK_POINT_GUID = "fbac3e32-f100-4292-8692-77240a42fd1a";
export const GH_POINT_MISSING_SOURCE = "TomoMissingStockPointSources";
const key = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const find = (node: ArchiveNode, name: string) => archiveEntries(node).find(field => key(field) === name);
const item = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({tag: "Item", attrs: {name, type, ...(index === undefined ? {} : {index: String(index)})}, children: [], text});
const axes = ["x", "y", "z"] as const;
type Axis = typeof axes[number];
type Point = Record<Axis, number>;
const number = (text: string) => {
  const trimmed = text.trim();
  if (!/^[+-]?(?:\d+(?:\.\d*)?|\.\d+)(?:[eE][+-]?\d+)?$/.test(trimmed)) return;
  const v = Number(trimmed);
  return Number.isFinite(v) ? v : undefined;
};
const numberText = (v: number) => Object.is(v, -0) ? "-0" : String(v);

// GH_IO binary stores type 51 as three comma-separated f64 values. GHX
// stores the same type under individual X/Y/Z fields; never flatten text
// across neighboring coordinate tags.
export function typedStockPoint(datum: ArchiveNode | undefined): Point | undefined {
  if (!datum || (datum.attrs.type_code ?? datum.attrs.type) !== "51" ||
    !["coordinate","point"].includes(key(datum))) return;
  const entries = archiveEntries(datum);
  const fields = entries.length ? axes.map(axis => {
    const values = entries.filter(field => key(field) === axis && !field.children.length);
    return values.length === 1 ? number(values[0].text) : undefined;
  }) : datum.text.split(",").map(number);
  if ((entries.length && entries.length !== 3) || fields.length !== 3) return;
  const [x,y,z] = fields;
  return x === undefined || y === undefined || z === undefined ? undefined : {x,y,z};
}

function singletonPoint(container: ArchiveNode) {
  const trees = archiveEntries(container).filter(field => key(field) === "persistentdata");
  if (trees.length !== 1) return;
  const tree = trees[0];
  const treeFields = archiveEntries(tree);
  if (treeFields.some(field => !["count","branch"].includes(key(field)))) return;
  const branches = treeFields.filter(field => key(field) === "branch");
  if (branches.length !== 1 || !singleCount(tree)) return;
  const branch = branches[0];
  const branchFields = archiveEntries(branch);
  if (branchFields.some(field => !["count","path","item"].includes(key(field)))) return;
  const leaves = branchFields.filter(field => key(field) === "item");
  if (leaves.length !== 1 || !singleCount(branch)) return;
  const leaf = leaves[0];
  const entries = archiveEntries(leaf);
  if (entries.length !== 1) return;
  const point = typedStockPoint(entries[0]);
  if (point) return {tree, branch, leaf, datum: entries[0], point};
}
function singleCount(node: ArchiveNode) {
  const counts = archiveEntries(node).filter(field => key(field) === "count");
  return !counts.length || counts.length === 1 && counts[0].text.trim() === "1";
}

export function inspectStockPoint(root: ArchiveNode) {
  const container = find(root, "container");
  if (!container || find(root, "guid")?.text.toLowerCase() !== GH_STOCK_POINT_GUID) return;
  const stored = singletonPoint(container);
  const entries = archiveEntries(container);
  const sources = entries.filter(field => key(field) === "source").map(field => field.text.toLowerCase());
  const count = find(container, "sourcecount")?.text.trim() ?? String(sources.length);
  const missing = find(container, GH_POINT_MISSING_SOURCE.toLowerCase())?.text === JSON.stringify([...sources].sort());
  const declared = /^\d+$/.test(count) ? Number(count) : sources.length;
  return {root, container, stored, sources, declared, missing};
}
export function readStockPointArchive(value: PinValue | undefined) {
  if (value?.kind !== "String") return;
  try { return inspectStockPoint(JSON.parse(value.value)); }
  catch { /* Missing or invalid archive metadata. */ }
}

// The ordinary TOMO-authored singleton already has a faithful stock authoring
// route. Keep a receipt only when there is extra Grasshopper-authored data
// (original metadata or a noncanonical branch), not redundant native params.
export function stockPointNeedsArchive(archive: NonNullable<ReturnType<typeof inspectStockPoint>>): boolean {
  const { root, container, stored } = archive;
  if (!stored || find(stored.branch,"path")?.text !== "{0}") return true;
  const extras = (parent: ArchiveNode, allowed: string[]) => archiveEntries(parent).some(field => !allowed.includes(key(field)));
  const attributes = find(container,"attributes");
  return extras(root,["guid","name","container"]) ||
    extras(container,["instanceguid","name","nickname","sourcecount","attributes","persistentdata"]) ||
    !!attributes && extras(attributes,["pivot"]);
}

export const stockPointSourceState = (inputs: readonly { from_node: string; from_pin: string }[]) =>
  JSON.stringify(inputs.map(w => [w.from_node,w.from_pin]));

export function stockPointParams(point: Point): Record<Axis, PinValue> {
  return {x:{kind:"Float",value:point.x}, y:{kind:"Float",value:point.y}, z:{kind:"Float",value:point.z}};
}

export function stockPointCoordinate(params: Record<string, PinValue>): Point | undefined {
  const [x,y,z] = axes.map(axis => {
    const arg = params[axis];
    return arg?.kind === "Float" && Number.isFinite(arg.value) ? arg.value : undefined;
  });
  return x === undefined || y === undefined || z === undefined ? undefined : {x,y,z};
}

export function stockPointArchiveXml(archive: NonNullable<ReturnType<typeof inspectStockPoint>>,
  index: number, instance: string, position: readonly [number,number],
  sources: string[], missing: boolean, edited?: Point): string {
  const {root,container,stored} = archive;
  const content = archiveEntries(container)
    .filter(field => !["source","sourcecount",GH_POINT_MISSING_SOURCE.toLowerCase()].includes(key(field)))
    .map(field => {
      if (key(field) === "instanceguid") return {...field,text:instance};
      if (key(field) === "attributes") return {...field,children:archiveEntries(field).map(prop => {
        if (key(prop) === "pivot") return {...prop,children:[],text:position.map(numberText).join(",")};
        if (key(prop) !== "bounds") return prop;
        if (prop.children.length) return {...prop,children:prop.children.map(axis => {
          const coord = key(axis) === "x" ? position[0] : key(axis) === "y" ? position[1] : undefined;
          return coord === undefined ? axis : {...axis,text:numberText(coord)};
        })};
        const rect = prop.text.split(",");
        return rect.length === 4 ? {...prop,text:[...position.map(numberText),...rect.slice(2)].join(",")} : prop;
      })};
      if (edited && stored && field === stored.tree && axes.some(axis => !Object.is(edited[axis], stored.point[axis]))) {
        const datum = {...stored.datum,text:axes.map(axis=>numberText(edited[axis])).join(","),children:[]};
        return {...field,children:archiveEntries(field).map(branch => branch !== stored.branch ? branch : {
          ...branch,children:archiveEntries(branch).map(leaf => leaf !== stored.leaf ? leaf : {...leaf,children:[datum]}),
        })};
      }
      return field;
    });
  content.push(item("SourceCount","3",String(sources.length)));
  content.push(...sources.map((source,i) => item("Source","9",source,i)));
  if (missing) content.push(item(GH_POINT_MISSING_SOURCE,"10",JSON.stringify(sources.map(s=>s.toLowerCase()).sort())));
  return xmlChunk({...root,attrs:{...root.attrs,index:String(index)},children:archiveEntries(root)
    .map(field => field === container ? {...container,children:content} : field)}).replace(/\r/g,"&#13;");
}
