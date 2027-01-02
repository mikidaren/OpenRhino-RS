import type { PinValue, Wire } from "../../types/blueprint";
import { archiveEntries, archiveLabel, xmlChunk, type ArchiveNode } from "./ghListItemArchive";

export const GH_STOCK_BOOLEAN_GUID = "cb95db89-6165-43b6-9c41-5702bc5bf137";
const GH_STOCK_TOGGLE_GUID = "2e78987b-9dfb-42a2-8b76-3923ac8bd91a";
export const STOCK_BOOLEAN_RELAY = "input.gh_boolean_relay";
const MISSING = "TomoMissingStockBooleanSource";
const ORIGINAL_SOURCES = "TomoOriginalStockBooleanSources";
const ORIGINAL_DATA = "TomoOriginalStockBooleanData";
const key = (node: ArchiveNode) => archiveLabel(node).toLowerCase();
const all = (node: ArchiveNode, name: string) => archiveEntries(node).filter(field => key(field) === name);
const get = (node: ArchiveNode, name: string) => all(node, name)[0];
const item = (name: string, type: string, text: string, index?: number): ArchiveNode =>
  ({ tag: "item", attrs: {name,type,...(index === undefined ? {} : {index:String(index)})}, text, children: [] });
const chunk = (name: string, children: ArchiveNode[], index?: number): ArchiveNode =>
  ({ tag: "chunk", attrs: {name,...(index === undefined ? {} : {index:String(index)})}, text:"", children });
const count = (node: ArchiveNode) => /^\d+$/.test(node.text.trim()) ? Number(node.text) : undefined;

function bool(node: ArchiveNode): boolean | undefined {
  if ((node.attrs.type_code ?? node.attrs.type) !== "1" || node.children.length) return;
  const text = node.text.trim().toLowerCase();
  return text === "true" ? true : text === "false" ? false : undefined;
}

function singleton(container: ArchiveNode) {
  const [tree] = all(container, "persistentdata");
  const branch = tree && get(tree, "branch"), leaf = branch && get(branch,"item");
  const datum = leaf && archiveEntries(leaf)[0];
  const one = (parent: ArchiveNode, child: ArchiveNode, siblings: string[]) =>
    archiveEntries(parent).every(field => field === child || siblings.includes(key(field))) &&
    all(parent,"count").length <= 1 && all(parent,"count").every(field => count(field) === 1);
  if (tree && branch && leaf && datum && key(datum) === "boolean" &&
      all(container,"persistentdata").length === 1 &&
      one(tree,branch,["count"]) && one(branch,leaf,["count","path"]) && one(leaf,datum,[]) &&
      all(branch,"path").length <= 1 && all(branch,"path").every(field=>field.text.trim() === "{0}") &&
      [branch,leaf].every(node=>node.attrs.index === undefined || node.attrs.index === "0")) {
    const value = bool(datum);
    if (value !== undefined) return {tree,branch,leaf,datum,value};
  }
}

export function inspectStockBoolean(root: ArchiveNode) {
  const container = get(root,"container");
  if (!container || get(root,"guid")?.text.toLowerCase() !== GH_STOCK_BOOLEAN_GUID) return;
  const sources = all(container,"source").map(field=>field.text.toLowerCase());
  const sourceCounts = all(container,"sourcecount");
  const declared = Math.max(sources.length,...sourceCounts.map(field=>count(field)??0));
  const missing = get(container,MISSING.toLowerCase())?.text === JSON.stringify(sources) ||
    sourceCounts.length > 1 || sourceCounts.some(field=>count(field)===undefined);
  const flags = archiveEntries(container).filter(field=>["invert","invertbooleans"].includes(key(field)));
  const invert = flags.length === 0 ? false : flags.length === 1 ? bool(flags[0]) : undefined;
  const plain = archiveEntries(container).every(field => {
    if (["reverse","graft","flatten","simplify"].includes(key(field))) return bool(field)===false;
    if (["mapping","datamapping"].includes(key(field))) return count(field)===0;
    return true;
  });
  const literal = singleton(container);
  return {root,container,sources,declared,missing,invert,plain,literal};
}

export function readStockBooleanArchive(value: PinValue | undefined) {
  if (value?.kind !== "String") return;
  try { return inspectStockBoolean(JSON.parse(value.value)); }
  catch { /* A malformed receipt cannot author a Boolean. */ }
}

function nativeToggleField(root: ArchiveNode, container: ArchiveNode) {
  const guid = get(root, "guid")?.text.trim().toLowerCase().replace(/^\{(.*)\}$/, "$1");
  return guid === GH_STOCK_TOGGLE_GUID ? get(container, "togglevalue") : undefined;
}

export function stockToggleValue(container: ArchiveNode) {
  const value = get(get(container,"toggle") ?? container,"value");
  return value && bool(value);
}

export function readBooleanToggleArchive(value: PinValue | undefined) {
  if (value?.kind !== "String") return;
  try {
    const root: ArchiveNode = JSON.parse(value.value);
    const container=get(root,"container"), guid=get(root,"guid")?.text.toLowerCase();
    if (container && guid && guid !== GH_STOCK_BOOLEAN_GUID) {
      // The actual stock toggle has a direct Boolean ToggleValue item.
      // Old exports may also carry an unrelated or stale Value alias.
      const native = nativeToggleField(root, container);
      return { root, container, value: native ? bool(native) : stockToggleValue(container) };
    }
  } catch { /* Invalid receipt. */ }
}

export const stockBooleanWireState = (inputs: readonly Wire[]) =>
  JSON.stringify(inputs.map(wire=>[wire.from_node,wire.from_pin]));

type ExportArchive = {root: ArchiveNode; container: ArchiveNode};
export function stockBooleanArchiveXml(archive: ExportArchive, index: number, instance: string,
    position: readonly [number,number], sources: string[], missing: boolean, edit?: boolean,
    mode: "parameter" | "toggle" = "parameter") {
  const {root,container} = archive;
  const stored = mode==="parameter" ? singleton(container) : undefined;
  const toggle = mode === "toggle" ? get(container, "toggle") : undefined;
  const nativeToggle = mode === "toggle" ? nativeToggleField(root, container) : undefined;
  const toggleText = mode === "toggle" && edit !== undefined ? edit ? "True" : "False" : undefined;
  const fields = archiveEntries(container).filter(field =>
    !["source","sourcecount",MISSING.toLowerCase(),ORIGINAL_SOURCES.toLowerCase()].includes(key(field)) &&
    !(toggleText !== undefined && (
      (nativeToggle || !toggle) && key(field) === "value" ||
      nativeToggle && key(field) === "togglevalue" && field !== nativeToggle))).map(field=>{
      if (toggleText !== undefined && field === nativeToggle)
        return { ...field, attrs: { ...field.attrs, type_code: "1", type_name: "gh_bool" }, text: toggleText, children: [] };
      if (toggleText !== undefined && field === toggle) {
        const children = archiveEntries(field).filter(prop => key(prop) !== "value");
        if (!nativeToggle) children.push(item("Value", "1", toggleText));
        return { ...field, children };
      }
      if (key(field)==="instanceguid") return {...field,text:instance};
      if (key(field)==="attributes") return {...field,children:archiveEntries(field).map(prop =>
        key(prop)==="pivot" ? {...prop,children:[],text:position.join(",")} : prop)};
      if (edit!==undefined && stored && field===stored.tree && edit!==stored.value)
        return {...field,children:archiveEntries(field).map(branch=>branch!==stored.branch?branch:{
          ...branch,children:archiveEntries(branch).map(leaf=>leaf!==stored.leaf?leaf:{
            ...leaf,children:[{...stored.datum,text:edit?"True":"False"}],
          }),
        })};
      return field;
    });
  if (edit!==undefined) {
    if (mode==="toggle") {
      if (!toggle && !nativeToggle) fields.push(item("Value","1",edit?"True":"False"));
    } else if (!stored && !get(container,"persistentdata")) fields.push(chunk("PersistentData",[
      item("Count","3","1"),chunk("Branch",[item("Count","3","1"),item("Path","10","{0}"),
        chunk("Item",[item("boolean","1",edit?"True":"False")],0)],0),
    ]));
  }
  if (mode==="parameter") {
    fields.push(item("SourceCount","3",String(sources.length)),
      ...sources.map((source,i)=>item("Source","9",source,i)));
    if (missing) {
      const original = get(container,ORIGINAL_SOURCES.toLowerCase())?.text ?? JSON.stringify(
        archiveEntries(container).filter(field=>["source","sourcecount"].includes(key(field))),
      );
      fields.push(item(MISSING,"10",JSON.stringify(sources.map(source=>source.toLowerCase()))),
        item(ORIGINAL_SOURCES,"10",original));
    }
    const raw = all(container,"persistentdata");
    if (!stored && raw.length && !get(container,ORIGINAL_DATA.toLowerCase()))
      fields.push(item(ORIGINAL_DATA,"10",JSON.stringify(raw)));
  }
  return xmlChunk({...root,attrs:{...root.attrs,index:String(index)},
    children:archiveEntries(root).map(field=>field===container?{...container,children:fields}:field)}).replace(/\r/g,"&#13;");
}
