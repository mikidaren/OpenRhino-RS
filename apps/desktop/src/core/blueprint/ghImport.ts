/*
 * Browser Grasshopper `.gh` / `.ghx` importer (Wave Q-23B) — pure TS.
 *
 * `.ghx` is the XML serialization of a GH_Archive; `.gh` is the same
 * archive gzip-compressed into a binary chunk tree. This module parses
 * both without any DOM dependency (own XML tokenizer, own DEFLATE/gzip
 * decoder with a `DecompressionStream` fast path), maps 40+ Grasshopper
 * components onto the OpenRhino 220-node catalog kinds, converts
 * GH_NumberSlider -> input.float/int_slider, GH_Group -> comment groups,
 * resolves `Source` GUID wires, preserves unmapped plugin nodes with
 * readable labels and warnings, and auto-wires event.on_build +
 * output.viewport for terminal geometry.
 *
 * Lazy-loaded by App/BlueprintCanvas via dynamic import() so the entry
 * chunk stays small.
 */
import type {
  BlueprintGraph,
  NodeInstance,
  NodeSpec,
  PinType,
  PinValue,
  Wire,
} from "../../types/blueprint";
import { buildCatalog, bv, fv, iv, sv, vecPin } from "./catalog";
import {
  dagHierarchicalLayout,
  estimateNodeHeightForLayout,
} from "./blueprintReadability";

export const GH_UNMAPPED_KIND = "gh.unmapped";
export const GH_NODE_WIDTH = 248;
const GH_EVENT_KIND = "event.on_build";
const GH_VIEWPORT_KIND = "output.viewport";
const GH_CURVE_PREVIEW_KIND = "output.curve_preview";

/** Structurally identical to BlueprintCanvas' BlueprintCommentGroup. */
export interface GhImportCommentGroup {
  id: string;
  label: string;
  nodeIds: string[];
  x: number;
  y: number;
  width: number;
  height: number;
  color: string;
}
export type ImportedCommentGroup = GhImportCommentGroup;
export type GhCommentGroup = GhImportCommentGroup;

export type GhImportFormat = "ghx-xml" | "gh-gzip-xml" | "gh-binary" | "xml";

export interface GhImportOptions {
  /** Force the graph name. */
  name?: string;
  /** Original file name (used for the graph name + diagnostics). */
  sourceName?: string;
  /** Catalog override (defaults to the built-in 220-node catalog). */
  catalog?: readonly NodeSpec[];
}

export interface GhImportResult {
  graph: BlueprintGraph;
  commentGroups: GhImportCommentGroup[];
  warnings: string[];
  mappedCount: number;
  unmappedCount: number;
  format: GhImportFormat;
  sourceName?: string;
}

/* ------------------------------------------------------------------ */
/* Grasshopper component -> OpenRhino kind mapping table               */
/* ------------------------------------------------------------------ */

/**
 * Keys are Grasshopper component / parameter names (matched case- and
 * separator-insensitively, against the serialized type name first, then
 * the component Name, then its NickName). Every value is a kind from the
 * 220-node catalog (verified by the ghImport test suite).
 */
export const GH_COMPONENT_MAP: Readonly<Record<string, string>> = {
  // Parameters / special objects
  NumberSlider: "input.float_slider",
  IntegerSlider: "input.int_slider",
  BooleanToggle: "input.bool_toggle",
  Boolean: "input.bool_toggle",
  GH_Boolean: "input.bool_toggle",
  Number: "input.float_slider",
  Integer: "input.int_slider",
  Point: "input.vec3",
  Vector: "math.make_vec3",
  Plane: "input.plane",
  Line: "curve.line",
  Curve: "curve.polyline",
  // Math
  Addition: "math.add",
  Add: "math.add",
  Subtraction: "math.sub",
  Subtract: "math.sub",
  Multiplication: "math.mul",
  Multiply: "math.mul",
  Division: "math.div",
  Divide: "math.div",
  Power: "math.pow",
  Exponent: "math.pow",
  Sine: "math.sin_cos",
  Cosine: "math.sin_cos",
  Tan: "math.sin_cos",
  RemapNumbers: "math.remap",
  Clamp: "math.clamp",
  ConstructPoint: "math.make_vec3",
  ConstructVector: "math.make_vec3",
  DeconstructVector: "math.break_vec3",
  DeconstructPoint: "math.break_vec3",
  ComponentX: "math.break_vec3",
  ComponentY: "math.break_vec3",
  ComponentZ: "math.break_vec3",
  // Curve primitives
  Line2Pt: "curve.line",
  SDLLine: "curve.line",
  Circle: "curve.circle",
  Rectangle: "curve.rectangle",
  Polygon: "curve.polygon",
  Arc: "curve.arc",
  Helix: "curve.helix",
  // Solid primitives
  Box: "solid.box",
  Sphere: "solid.sphere",
  Cylinder: "solid.cylinder",
  Cone: "solid.cone",
  Torus: "solid.torus",
  PlaneSurface: "solid.plane",
  Extrude: "solid.extrude",
  Revolve: "solid.revolve",
  Pipe: "solid.pipe",
  Sweep1: "nurbs.sweep1",
  Sweep: "nurbs.sweep1",
  Sweep2: "nurbs.sweep2",
  Loft: "list.loft_curve_list",
  LoftCurveList: "list.loft_curve_list",
  // Transforms
  Move: "transform.move",
  Rotate: "transform.rotate_axis",
  RotateZ: "transform.rotate_z",
  Scale: "transform.scale",
  Mirror: "transform.mirror",
  Orient: "transform.orient",
  Twist: "transform.twist",
  Taper: "transform.taper",
  Bend: "transform.bend",
  Shear: "transform.shear",
  LinearArray: "transform.linear_array",
  PolarArray: "transform.polar_array",
  Array: "transform.linear_array",
  // Booleans
  BooleanUnion: "solid.boolean_union",
  Union: "solid.boolean_union",
  BooleanDifference: "solid.boolean_difference",
  Difference: "solid.boolean_difference",
  BooleanIntersection: "solid.boolean_intersection",
  Intersection: "solid.boolean_intersection",
  SplitBrep: "solid.boolean_split",
  // Lists / series
  Series: "list.series",
  Range: "list.range",
  NumberRange: "list.range",
  ListItem: "list.get_float",
  Item: "list.get_float",
  ListLength: "list.length",
  Length: "list.length",
  CullPattern: "list.cull_pattern",
  ShiftList: "list.shift",
  Weave: "list.weave",
  Dispatch: "list.dispatch",
  ReverseList: "list.sub_list",
  SubList: "list.sub_list",
  DivideCurve: "list.curve_divide",
  Interpolate: "list.nurbs_from_points",
  Polyline: "list.polyline_from_points",
  CopyToPoints: "list.copy_to_points",
  // Curve operations
  OffsetCurve: "nurbs.offset_curve",
  FilletCurve: "curve.fillet_corners",
  Fillet: "curve.fillet_corners",
  RebuildCurve: "nurbs.rebuild_curve",
  SimplifyCurve: "nurbs.rebuild_curve",
  // Analysis
  Area: "math.section_props_2d",
  MassProperties: "math.brep_mass_props",
  Volume: "math.brep_mass_props",
  // Display / output
  CustomPreview: "output.viewport",
  Bake: "output.viewport",
  Preview: "output.viewport",
};

const GH_NICKNAME_MAP: Readonly<Record<string, string>> = {
  "+": "math.add",
  "-": "math.sub",
  "*": "math.mul",
  "×": "math.mul",
  "/": "math.div",
  "÷": "math.div",
  "^": "math.pow",
};

function normKey(text: string): string {
  return text.toLowerCase().replace(/[^a-z0-9]/g, "");
}

const GH_COMPONENT_MAP_NORMALIZED: ReadonlyMap<string, string> = (() => {
  const map = new Map<string, string>();
  for (const [key, kind] of Object.entries(GH_COMPONENT_MAP)) {
    map.set(normKey(key), kind);
  }
  return map;
})();

/* ------------------------------------------------------------------ */
/* Tiny XML parser (no DOM)                                            */
/* ------------------------------------------------------------------ */

interface XNode {
  tag: string;
  attrs: Record<string, string>;
  children: XNode[];
  text: string;
}

function decodeEntities(raw: string): string {
  return raw
    .replace(/&#x([0-9a-fA-F]+);/g, (_, hex) => {
      const code = Number.parseInt(hex, 16);
      return Number.isFinite(code) ? String.fromCodePoint(code) : "";
    })
    .replace(/&#(\d+);/g, (_, dec) => {
      const code = Number.parseInt(dec, 10);
      return Number.isFinite(code) ? String.fromCodePoint(code) : "";
    })
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&lt;/g, "<")
    .replace(/&gt;/g, ">")
    .replace(/&amp;/g, "&");
}

function parseXml(text: string): XNode {
  const root: XNode = { tag: "#root", attrs: {}, children: [], text: "" };
  const stack: XNode[] = [root];
  let i = 0;
  const n = text.length;
  const pushText = (raw: string) => {
    if (!raw) return;
    const decoded = decodeEntities(raw);
    const top = stack[stack.length - 1];
    top.text += decoded;
  };
  while (i < n) {
    const lt = text.indexOf("<", i);
    if (lt === -1) {
      pushText(text.slice(i));
      break;
    }
    if (lt > i) pushText(text.slice(i, lt));
    if (text.startsWith("<!--", lt)) {
      const end = text.indexOf("-->", lt + 4);
      i = end === -1 ? n : end + 3;
      continue;
    }
    if (text.startsWith("<![CDATA[", lt)) {
      const end = text.indexOf("]]>", lt + 9);
      const content = text.slice(lt + 9, end === -1 ? n : end);
      stack[stack.length - 1].text += content;
      i = end === -1 ? n : end + 3;
      continue;
    }
    if (text.startsWith("<?", lt) || text.startsWith("<!", lt)) {
      const end = text.indexOf(">", lt + 2);
      i = end === -1 ? n : end + 1;
      continue;
    }
    if (text.startsWith("</", lt)) {
      const end = text.indexOf(">", lt + 2);
      const tag = text.slice(lt + 2, end === -1 ? n : end).trim();
      // Pop to the matching open element (tolerant of minor imbalance).
      for (let s = stack.length - 1; s > 0; s--) {
        if (stack[s].tag.toLowerCase() === tag.toLowerCase()) {
          stack.length = s;
          break;
        }
      }
      i = end === -1 ? n : end + 1;
      continue;
    }
    // Opening tag.
    let j = lt + 1;
    let tag = "";
    while (j < n && !/[\s/>]/.test(text[j])) {
      tag += text[j];
      j++;
    }
    const node: XNode = { tag, attrs: {}, children: [], text: "" };
    let selfClosing = false;
    while (j < n) {
      while (j < n && /\s/.test(text[j])) j++;
      if (text.startsWith("/>", j)) {
        selfClosing = true;
        j += 2;
        break;
      }
      if (text[j] === ">") {
        j++;
        break;
      }
      let attrName = "";
      while (j < n && !/[\s=/>]/.test(text[j])) {
        attrName += text[j];
        j++;
      }
      while (j < n && /\s/.test(text[j])) j++;
      let attrValue = "";
      if (text[j] === "=") {
        j++;
        while (j < n && /\s/.test(text[j])) j++;
        const quote = text[j];
        if (quote === '"' || quote === "'") {
          const endQ = text.indexOf(quote, j + 1);
          attrValue = text.slice(j + 1, endQ === -1 ? n : endQ);
          j = endQ === -1 ? n : endQ + 1;
        } else {
          const start = j;
          while (j < n && !/[\s>]/.test(text[j])) j++;
          attrValue = text.slice(start, j);
        }
      }
      if (attrName) node.attrs[attrName] = decodeEntities(attrValue);
      if (j >= n) break;
    }
    stack[stack.length - 1].children.push(node);
    if (!selfClosing) stack.push(node);
    i = j;
  }
  return root;
}

function getAttrCI(node: XNode, names: string[]): string | undefined {
  const wanted = new Set(names.map((x) => x.toLowerCase()));
  for (const [key, value] of Object.entries(node.attrs)) {
    if (wanted.has(key.toLowerCase()) && value.trim() !== "") return value.trim();
  }
  return undefined;
}

function textContent(node: XNode): string {
  let out = node.text;
  for (const child of node.children) out += textContent(child);
  return out;
}

const OBJECT_TAGS = new Set([
  "object",
  "component",
  "instance",
  "documentobject",
  "gh_object",
  "gh_component",
]);
const STRUCTURAL_TAGS = new Set([
  "archive",
  "document",
  "definition",
  "container",
  "attributes",
  "definitionobjects",
  "wires",
  "groups",
  "camera",
  "properties",
  "#root",
]);

function tagContainsItem(node: XNode, itemNames: string[], depth: number): boolean {
  if (depth < 0) return false;
  const wanted = new Set(itemNames.map((x) => x.toLowerCase()));
  for (const child of node.children) {
    const childTag = child.tag.toLowerCase();
    if (childTag === "item") {
      const name = getAttrCI(child, ["name", "id"]);
      if (name && wanted.has(name.toLowerCase())) return true;
    }
    if (tagContainsItem(child, itemNames, depth - 1)) return true;
  }
  return false;
}

function isObjectCandidate(node: XNode): boolean {
  if (node.attrs["data-gh-object"] === "1") return true;
  const tag = node.tag.toLowerCase();
  if (tag === "chunk" && (getAttrCI(node, ["name"]) ?? "").toLowerCase() === "object") return true;
  if (OBJECT_TAGS.has(tag)) return true;
  if (STRUCTURAL_TAGS.has(tag)) return false;
  const type = getAttrCI(node, ["type", "class", "classname", "componenttype"]);
  if (type && tagContainsItem(node, ["InstanceGuid", "InstanceID"], 3)) return true;
  return false;
}

function findObjectElements(root: XNode): XNode[] {
  const found: XNode[] = [];
  const walk = (node: XNode) => {
    for (const child of node.children) {
      if (isObjectCandidate(child)) {
        found.push(child);
        continue; // params live inside objects; do not descend for more objects
      }
      walk(child);
    }
  };
  walk(root);
  return found;
}

function isParamElement(node: XNode): boolean {
  const tag = node.tag.toLowerCase();
  if (tag === "chunk" && /^param_(input|output)$/i.test(getAttrCI(node, ["name"]) ?? "")) return true;
  if (
    tag === "param" ||
    tag === "parameter" ||
    tag === "gh_param" ||
    tag === "inputparam" ||
    tag === "outputparam" ||
    tag === "port" ||
    tag === "pin"
  ) {
    return true;
  }
  if (tag === "input" || tag === "output") {
    return Boolean(
      getAttrCI(node, ["name", "nickname", "guid", "instanceguid", "source", "value"]) ||
        node.children.some((c) => c.tag.toLowerCase() === "item"),
    );
  }
  // Binary chunks name parameter classes directly ("FloatParameter", ...).
  return /param/i.test(node.tag) && !OBJECT_TAGS.has(tag);
}

function isGroupElementTag(tag: string): boolean {
  return tag.toLowerCase() === "object" || OBJECT_TAGS.has(tag.toLowerCase());
}

/** Collect `<Item name=...>` texts under `node`, skipping nested objects/params. */
function collectItems(
  node: XNode,
  options: { skipParams: boolean; skipNestedObjects: boolean },
): Map<string, string[]> {
  const map = new Map<string, string[]>();
  const walk = (el: XNode, isRoot: boolean) => {
    for (const child of el.children) {
      const tag = child.tag.toLowerCase();
      if (!isRoot || child !== el) {
        if (options.skipNestedObjects && isGroupElementTag(child.tag)) continue;
        if (options.skipParams && isParamElement(child)) continue;
      }
      if (tag === "item") {
        const name = getAttrCI(child, ["name", "id", "key"]);
        if (name) {
          const arr = map.get(name) ?? [];
          arr.push(textContent(child).trim());
          map.set(name, arr);
          continue;
        }
      }
      walk(child, false);
    }
  };
  walk(node, true);
  return map;
}

function itemLookup(items: Map<string, string[]>): Map<string, string> {
  const map = new Map<string, string>();
  for (const [key, values] of items) {
    const nk = normKey(key);
    if (!map.has(nk) && values.length > 0) map.set(nk, values[0]);
  }
  return map;
}

function getNamedValue(
  lookup: Map<string, string>,
  aliases: readonly string[],
): string | undefined {
  for (const alias of aliases) {
    const nk = normKey(alias);
    if (lookup.has(nk)) return lookup.get(nk);
  }
  return undefined;
}

/* ------------------------------------------------------------------ */
/* Value parsing helpers                                               */
/* ------------------------------------------------------------------ */

const NUMBER_RE = /[-+]?(?:\d+\.\d+|\d+|\.\d+)(?:[eE][-+]?\d+)?/g;

function parseNumbers(text: string): number[] {
  if (!text) return [];
  const matches = text.match(NUMBER_RE);
  if (!matches) return [];
  return matches
    .map((m) => Number.parseFloat(m))
    .filter((v) => Number.isFinite(v));
}

function parseFirstNumber(text: string | undefined): number | undefined {
  if (text === undefined) return undefined;
  const nums = parseNumbers(text);
  return nums.length > 0 ? nums[0] : undefined;
}

function parseBoolText(text: string | undefined): boolean | undefined {
  if (text === undefined) return undefined;
  const t = text.trim().toLowerCase();
  if (["true", "1", "yes", "on"].includes(t)) return true;
  if (["false", "0", "no", "off", ""].includes(t)) return false;
  const n = parseFirstNumber(t);
  return n === undefined ? undefined : n !== 0;
}

function parseGuidList(text: string): string[] {
  if (!text) return [];
  return text
    .split(/[\s,;]+/)
    .map((s) => s.trim())
    .filter((s) => s.length >= 4 && /[a-f0-9-]/i.test(s) && /\d/.test(s));
}

function slugifyPinId(name: string, fallback: string): string {
  const slug = name
    .replace(/([a-z0-9])([A-Z])/g, "$1_$2")
    .replace(/[^a-zA-Z0-9]+/g, "_")
    .replace(/^_+|_+$/g, "")
    .toLowerCase()
    .replace(/^(\d)/, "p_$1");
  return slug || fallback;
}

function cleanGuid(raw: string | undefined): string {
  if (!raw) return "";
  return raw.trim().replace(/^\{/, "").replace(/\}$/, "");
}

function sanitizeNodeId(raw: string, fallback: string): string {
  const cleaned = raw
    .trim()
    .replace(/[{}]/g, "")
    .replace(/[^a-zA-Z0-9_-]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return cleaned || fallback;
}

function formatGuidBytes(bytes: Uint8Array): string {
  const hex = (offset: number, length: number) =>
    [...bytes.slice(offset, offset + length)]
      .map((b) => b.toString(16).padStart(2, "0"))
      .join("");
  // .NET Guid byte order: first three components are little-endian.
  const le32 = [3, 2, 1, 0].map((s) => bytes[s].toString(16).padStart(2, "0")).join("");
  const le16a = [5, 4].map((s) => bytes[s].toString(16).padStart(2, "0")).join("");
  const le16b = [7, 6].map((s) => bytes[s].toString(16).padStart(2, "0")).join("");
  return `${le32}-${le16a}-${le16b}-${hex(8, 2)}-${hex(10, 6)}`;
}

/* ------------------------------------------------------------------ */
/* GH object / parameter extraction                                    */
/* ------------------------------------------------------------------ */

type ParamDirection = "Input" | "Output";

interface GhParamInfo {
  name: string;
  nickName: string;
  guid: string;
  typeName: string;
  direction?: ParamDirection;
  sources: string[];
  items: Map<string, string[]>;
  element: XNode;
}

interface GhObjectInfo {
  element: XNode;
  typeName: string;
  name: string;
  nickName: string;
  instanceGuid: string;
  componentGuid: string;
  items: Map<string, string[]>;
  lookup: Map<string, string>;
  params: GhParamInfo[];
  bounds?: { x: number; y: number; width: number; height: number };
  index: number;
}

function directionFromContext(
  node: XNode,
  inherited: ParamDirection | undefined,
): ParamDirection | undefined {
  const tag = node.tag.toLowerCase();
  if (tag === "inputs" || tag === "input") return "Input";
  if (tag === "outputs" || tag === "output") return "Output";
  const nameAttr = getAttrCI(node, ["name", "group", "id"]) ?? "";
  const nk = normKey(nameAttr);
  if (tag === "chunk" && /^param_?inputs?$/i.test(nameAttr.trim())) return "Input";
  if (tag === "chunk" && /^param_?outputs?$/i.test(nameAttr.trim())) return "Output";
  if (nk === "inputs" || nk === "inputparams" || nk === "paraminput" || nk === "paraminputs") return "Input";
  if (nk === "outputs" || nk === "outputparams" || nk === "paramoutput" || nk === "paramoutputs") return "Output";
  if (/output/.test(tag)) return "Output";
  if (/input/.test(tag)) return "Input";
  return inherited;
}

function sourcesFromElement(node: XNode, items: Map<string, string[]>): string[] {
  const out: string[] = [];
  const lookup = itemLookup(items);
  for (const alias of ["Source", "Sources", "SourceGuid", "SourceGuids", "SourceID", "From", "WireSource"]) {
    const single = lookup.get(normKey(alias));
    if (single) out.push(...parseGuidList(single));
    const multi = items.get(alias);
    if (multi) for (const v of multi) out.push(...parseGuidList(v));
  }
  const attrSources = getAttrCI(node, ["Source", "Sources", "SourceGuid", "SourceGuids"]);
  if (attrSources) out.push(...parseGuidList(attrSources));
  const collectChildSources = (el: XNode) => {
    for (const child of el.children) {
      const t = child.tag.toLowerCase();
      if (t === "source" || t === "sourceguid") {
        const g =
          getAttrCI(child, ["guid", "instanceguid", "id", "value"]) ??
          textContent(child).trim();
        out.push(...parseGuidList(g));
      }
      collectChildSources(child);
    }
  };
  collectChildSources(node);
  return [...new Set(out.map((g) => cleanGuid(g)).filter(Boolean))];
}

function extractParams(objectElement: XNode): GhParamInfo[] {
  const params: GhParamInfo[] = [];
  const walk = (el: XNode, inherited: ParamDirection | undefined) => {
    for (const child of el.children) {
      if (isGroupElementTag(child.tag)) continue; // nested object, not our param
      const dir = directionFromContext(child, inherited);
      if (isParamElement(child)) {
        const items = collectItems(child, { skipParams: false, skipNestedObjects: true });
        const lookup = itemLookup(items);
        const attrParamName = getAttrCI(child, ["name", "paramname", "caption"]);
        const name =
          (attrParamName && !/^param_(input|output)$/i.test(attrParamName) ? attrParamName : undefined) ??
          getNamedValue(lookup, ["Name", "ParamName", "Caption"]) ??
          "";
        const nickName =
          getAttrCI(child, ["nickname", "nick"]) ??
          getNamedValue(lookup, ["NickName", "Nickname"]) ??
          "";
        const guid = cleanGuid(
          getAttrCI(child, ["InstanceGuid", "Guid", "GUID", "ID", "InstanceID"]) ??
            getNamedValue(lookup, ["InstanceGuid", "Guid"]) ??
            "",
        );
        const typeName =
          getAttrCI(child, ["type", "Type", "ParamType", "class"]) ??
          getNamedValue(lookup, ["Type", "ParamType"]) ??
          child.tag;
        const ownDirection =
          dir ??
          (/Geneitter|input/i.test(typeName) && /output/i.test(typeName)
            ? undefined
            : /output/i.test(typeName)
              ? "Output"
              : /input/i.test(typeName)
                ? "Input"
                : undefined);
        params.push({
          name,
          nickName,
          guid,
          typeName,
          direction: ownDirection,
          sources: sourcesFromElement(child, items),
          items,
          element: child,
        });
        continue;
      }
      walk(child, dir);
    }
  };
  walk(objectElement, undefined);
  return params;
}

function parseBoundsText(
  text: string,
): { x: number; y: number; width: number; height: number } | undefined {
  const labelled = (key: string): number | undefined => {
    const m = new RegExp(`${key}\\s*=\\s*([-+]?\\d+(?:\\.\\d+)?)`, "i").exec(text);
    return m ? Number.parseFloat(m[1]) : undefined;
  };
  const x = labelled("X");
  const y = labelled("Y");
  const w = labelled("Width");
  const h = labelled("Height");
  if (x !== undefined && y !== undefined) {
    return { x, y, width: w ?? GH_NODE_WIDTH, height: h ?? 180 };
  }
  const nums = parseNumbers(text);
  if (nums.length >= 4) return { x: nums[0], y: nums[1], width: nums[2], height: nums[3] };
  if (nums.length === 2) return { x: nums[0], y: nums[1], width: GH_NODE_WIDTH, height: 180 };
  return undefined;
}

function extractBounds(objectElement: XNode, lookup: Map<string, string>): GhObjectInfo["bounds"] {
  for (const key of ["Bounds", "BoundingBox", "Rectangle", "Position", "Location"]) {
    const text = lookup.get(normKey(key));
    if (text) {
      const parsed = parseBoundsText(text);
      if (parsed) return parsed;
    }
  }
  // Element forms: <Bounds x=".." y=".." width=".." height=".."/> etc.
  let found: GhObjectInfo["bounds"];
  const walk = (el: XNode) => {
    if (found) return;
    for (const child of el.children) {
      if (isGroupElementTag(child.tag) || isParamElement(child)) continue;
      const tag = child.tag.toLowerCase();
      if (["bounds", "position", "location", "rectangle", "boundingbox"].includes(tag)) {
        const x = parseFirstNumber(getAttrCI(child, ["x", "X", "left"]));
        const y = parseFirstNumber(getAttrCI(child, ["y", "Y", "top"]));
        const w = parseFirstNumber(getAttrCI(child, ["width", "Width", "w"]));
        const h = parseFirstNumber(getAttrCI(child, ["height", "Height", "h"]));
        if (x !== undefined && y !== undefined) {
          found = { x, y, width: w ?? GH_NODE_WIDTH, height: h ?? 180 };
          return;
        }
        const parsed = parseBoundsText(textContent(child).trim());
        if (parsed) {
          found = parsed;
          return;
        }
      }
      walk(child);
      if (found) return;
    }
  };
  walk(objectElement);
  return found;
}

function extractObjectInfo(element: XNode, index: number): GhObjectInfo {
  const items = collectItems(element, { skipParams: true, skipNestedObjects: true });
  const lookup = itemLookup(items);
  const attrType = getAttrCI(element, [
    "type",
    "Type",
    "class",
    "ClassName",
    "componenttype",
    "typename",
  ]);
  const itemType = getNamedValue(lookup, ["Type", "ComponentType", "ClassName", "GHType"]);
  const typeName = attrType ?? itemType ?? (isGroupElementTag(element.tag) ? "" : element.tag);
  const instanceGuid = cleanGuid(
    getAttrCI(element, ["InstanceGuid", "instanceguid", "Guid", "GUID", "InstanceID", "id"]) ??
      getNamedValue(lookup, ["InstanceGuid", "InstanceGuid".toLowerCase(), "InstanceID"]) ??
      "",
  );
  const componentGuid = cleanGuid(
    getAttrCI(element, ["ID_Guid", "ComponentGuid", "TypeGuid"]) ??
      getNamedValue(lookup, ["ID_Guid", "IDGuid", "ComponentGuid", "TypeGuid"]) ??
      "",
  );
  const attrObjectName = getAttrCI(element, ["name", "Name"]);
  const name =
    (attrObjectName &&
    !(element.tag.toLowerCase() === "chunk" && /^object$/i.test(attrObjectName))
      ? attrObjectName
      : undefined) ??
    getNamedValue(lookup, ["Name", "InstanceName"]) ??
    "";
  const nickName =
    getAttrCI(element, ["nickname", "NickName"]) ??
    getNamedValue(lookup, ["NickName", "Nickname", "Abbreviation"]) ??
    "";
  const params = extractParams(element);
  return {
    element,
    typeName,
    name,
    nickName,
    instanceGuid,
    componentGuid,
    items,
    lookup,
    params,
    bounds: extractBounds(element, lookup),
    index,
  };
}

function lastTypeSegment(typeName: string): string {
  const parts = typeName.split(/[.:]/).filter(Boolean);
  return parts.length > 0 ? parts[parts.length - 1] : typeName;
}

function isGroupObject(obj: GhObjectInfo): boolean {
  const candidates = [
    normKey(lastTypeSegment(obj.typeName)),
    normKey(obj.name),
    normKey(obj.nickName),
    normKey(obj.typeName),
  ];
  return candidates.some((c) => c === "group" || c === "ghgroup" || c === "scribble" || c === "ghscribble");
}

function hasPlaneParam(obj: GhObjectInfo): boolean {
  return obj.params.some(
    (p) =>
      normKey(p.name) === "plane" ||
      normKey(lastTypeSegment(p.typeName)).includes("plane"),
  );
}

/* ------------------------------------------------------------------ */
/* Kind selection + parameter building                                 */
/* ------------------------------------------------------------------ */

function sliderKindFor(obj: GhObjectInfo): string {
  const typeText = [
    getNamedValue(obj.lookup, ["SliderType", "SliderClass", "Type"]),
    obj.typeName,
  ]
    .filter(Boolean)
    .join(" ");
  if (/int/i.test(typeText) && !/point/i.test(typeText)) return "input.int_slider";
  if (!/float|double|real/i.test(typeText)) {
    const decimals = parseFirstNumber(getNamedValue(obj.lookup, ["Decimals", "DecimalPlaces", "Precision"]));
    const min = parseFirstNumber(getNamedValue(obj.lookup, ["Minimum", "Min", "RangeMin"]));
    const max = parseFirstNumber(getNamedValue(obj.lookup, ["Maximum", "Max", "RangeMax"]));
    const value = parseFirstNumber(getNamedValue(obj.lookup, ["Value", "Current"]));
    const integral = (v: number | undefined) => v === undefined || Number.isInteger(v);
    if (decimals === 0 && integral(min) && integral(max) && integral(value)) {
      return "input.int_slider";
    }
  }
  return "input.float_slider";
}

function chooseKind(obj: GhObjectInfo): { kind: string; mapped: boolean } {
  const nick = obj.nickName.trim();
  if (nick && GH_NICKNAME_MAP[nick]) return { kind: GH_NICKNAME_MAP[nick], mapped: true };
  const typeLast = lastTypeSegment(obj.typeName);
  const candidates = [
    typeLast,
    obj.typeName,
    obj.name,
    obj.nickName,
    // Serialized GHX often only carries the component GUID + Name; the
    // Name item above covers that case.
  ].filter((c) => c.trim() !== "");
  for (const candidate of candidates) {
    const nk = normKey(candidate);
    // Serialized Grasshopper class names carry a "GH_" prefix
    // (e.g. "GH_NumberSlider", "GH_Box") — match those too.
    const variants =
      nk.startsWith("gh") && nk.length > 2 ? [nk, nk.slice(2)] : [nk];
    for (const variant of variants) {
      if (variant === "numberslider" || variant === "slider") {
        return { kind: sliderKindFor(obj), mapped: true };
      }
    }
    const mapped =
      GH_COMPONENT_MAP_NORMALIZED.get(nk) ??
      (variants.length > 1 ? GH_COMPONENT_MAP_NORMALIZED.get(variants[1]) : undefined);
    if (mapped) {
      // Plane-based variants when a Plane input feeds the component.
      if (mapped === "curve.circle" && hasPlaneParam(obj)) return { kind: "curve.circle_plane", mapped: true };
      if (mapped === "curve.rectangle" && hasPlaneParam(obj)) return { kind: "curve.rectangle_plane", mapped: true };
      if (mapped === "curve.arc" && hasPlaneParam(obj)) return { kind: "curve.arc_plane", mapped: true };
      return { kind: mapped, mapped: true };
    }
  }
  return { kind: GH_UNMAPPED_KIND, mapped: false };
}

function readableGhLabel(obj: GhObjectInfo): string {
  const typeLast = lastTypeSegment(obj.typeName);
  const genericNames = new Set([
    normKey(typeLast),
    "numberslider",
    "component",
    "object",
    "ghcomponent",
  ]);
  const candidates = [obj.name, obj.nickName, typeLast];
  for (const candidate of candidates) {
    const trimmed = candidate.trim();
    if (!trimmed) continue;
    if (genericNames.has(normKey(trimmed)) && trimmed !== typeLast) continue;
    if (trimmed.length === 1 && "+-*/×÷^".includes(trimmed)) continue;
    return trimmed;
  }
  return typeLast || obj.name || obj.nickName || "Component";
}

function sliderLabel(obj: GhObjectInfo): string {
  for (const candidate of [obj.nickName, obj.name]) {
    const trimmed = candidate.trim();
    if (!trimmed) continue;
    const nk = normKey(trimmed);
    if (nk === "num" || nk === "numberslider" || nk === "slider") continue;
    return trimmed;
  }
  return readableGhLabel(obj);
}

const PIN_ALIASES: Readonly<Record<string, readonly string[]>> = {
  radius: ["Radius", "R"],
  width: ["Width", "XSize", "W", "SizeX"],
  depth: ["Depth", "YSize", "D", "SizeY"],
  height: ["Height", "ZSize", "H", "SizeZ"],
  segments: ["Segments", "Count", "Resolution"],
  count: ["Count", "Steps", "Number", "Amount"],
  start: ["Start", "Point0", "A", "P0", "From"],
  end: ["End", "Point1", "B", "P1", "To"],
  center: ["Center", "Centre", "PlaneOrigin", "Origin"],
  base: ["Base", "Origin", "PlaneOrigin"],
  origin: ["Origin", "PlaneOrigin", "Base"],
  offset: ["Offset", "Vector", "Displacement", "Translation"],
  direction: ["Direction", "Vector", "ExtrusionVector"],
  axis: ["Axis", "Direction"],
  normal: ["Normal", "PlaneNormal"],
  up: ["Up", "UpVector"],
  angle_deg: ["AngleDeg", "AngleDegrees", "Angle", "Radians"],
  start_deg: ["StartDeg", "StartAngle", "Angle1", "Start"],
  end_deg: ["EndDeg", "EndAngle", "Angle2", "End"],
  turns: ["Turns", "NumberOfTurns"],
  major_radius: ["MajorRadius", "Radius1", "R1", "MainRadius", "Radius"],
  minor_radius: ["MinorRadius", "Radius2", "R2"],
  rx: ["RadiusX", "RX", "XRadius"],
  ry: ["RadiusY", "RY", "YRadius"],
  rz: ["RadiusZ", "RZ", "ZRadius"],
  base_ref: ["Base", "ExponentBase"] ,
  exp: ["Exponent", "Exp", "Power"],
  factor: ["Factor", "Scale"],
  step: ["Step", "Vector", "Offset"],
  index: ["Index", "ItemIndex"],
  sides: ["Sides", "SideCount"],
  tolerance: ["Tolerance", "Tol"],
  samples: ["Samples", "SampleCount"],
};

function paramScalarText(param: GhParamInfo): string | undefined {
  const lookup = itemLookup(param.items);
  return getNamedValue(lookup, ["Value", "StaticValue", "Default", "Amount", "Current", "State"]);
}

function paramNamedValue(obj: GhObjectInfo, aliases: readonly string[]): string | undefined {
  const wanted = new Set(aliases.map(normKey));
  for (const param of obj.params) {
    if (wanted.has(normKey(param.name)) || wanted.has(normKey(param.nickName))) {
      const text = paramScalarText(param);
      if (text !== undefined && text.trim() !== "") return text;
    }
  }
  return undefined;
}

function getItemOrParam(obj: GhObjectInfo, aliases: readonly string[]): string | undefined {
  return getNamedValue(obj.lookup, aliases) ?? paramNamedValue(obj, aliases);
}

function vecFromText(text: string | undefined): { x: number; y: number; z: number } | undefined {
  if (!text) return undefined;
  const nums = parseNumbers(text);
  if (nums.length >= 3) return { x: nums[0], y: nums[1], z: nums[2] };
  return undefined;
}

function vecFromObj(
  obj: GhObjectInfo,
  aliases: readonly string[],
): { x: number; y: number; z: number } | undefined {
  for (const alias of aliases) {
    const direct = vecFromText(getItemOrParam(obj, [alias]));
    if (direct) return direct;
  }
  // Split X/Y/Z items under the alias (or bare X/Y/Z at object level).
  const axis = (suffix: string): number | undefined => {
    for (const alias of aliases) {
      const v = parseFirstNumber(getItemOrParam(obj, [`${alias}${suffix}`]));
      if (v !== undefined) return v;
    }
    return parseFirstNumber(getItemOrParam(obj, [suffix]));
  };
  const x = axis("X");
  const y = axis("Y");
  const z = axis("Z");
  if (x !== undefined && y !== undefined && z !== undefined) return { x, y, z };
  // Param-level X/Y/Z under a matching param name.
  const wanted = new Set(aliases.map(normKey));
  for (const param of obj.params) {
    if (!wanted.has(normKey(param.name)) && !wanted.has(normKey(param.nickName))) continue;
    const lookup = itemLookup(param.items);
    const px = parseFirstNumber(lookup.get("x"));
    const py = parseFirstNumber(lookup.get("y"));
    const pz = parseFirstNumber(lookup.get("z"));
    if (px !== undefined && py !== undefined && pz !== undefined) return { x: px, y: py, z: pz };
  }
  return undefined;
}

function planeOriginOf(obj: GhObjectInfo): { x: number; y: number; z: number } | undefined {
  return vecFromObj(obj, ["Plane", "PlaneOrigin"]);
}

const RAD_TO_DEG = 180 / Math.PI;

function buildSliderParams(obj: GhObjectInfo, kind: string): Record<string, PinValue> {
  const isInt = kind === "input.int_slider";
  let min = parseFirstNumber(getItemOrParam(obj, ["Minimum", "Min", "RangeMin", "Low"]));
  let max = parseFirstNumber(getItemOrParam(obj, ["Maximum", "Max", "RangeMax", "High"]));
  let value = parseFirstNumber(getItemOrParam(obj, ["Value", "Current", "Amount"]));
  if (min === undefined || max === undefined) {
    const domain = getItemOrParam(obj, ["Domain", "Range", "Interval"]);
    if (domain) {
      const nums = parseNumbers(domain);
      if (nums.length >= 2) {
        min = min ?? nums[0];
        max = max ?? nums[1];
      }
    }
  }
  if (min === undefined) min = 0;
  if (max === undefined) max = isInt ? 10 : 1;
  if (max <= min) max = min + (isInt ? 10 : 1);
  if (value === undefined) value = min;
  value = Math.min(max, Math.max(min, value));
  return isInt
    ? { value: iv(Math.round(value)), min: iv(Math.round(min)), max: iv(Math.round(max)) }
    : { value: fv(value), min: fv(min), max: fv(max) };
}

function pinValueForType(
  pinType: PinType,
  text: string,
): PinValue | null {
  switch (pinType) {
    case "Float": {
      const n = parseFirstNumber(text);
      return n === undefined ? null : fv(n);
    }
    case "Int": {
      const n = parseFirstNumber(text);
      return n === undefined ? null : iv(Math.round(n));
    }
    case "Bool": {
      const b = parseBoolText(text);
      return b === undefined ? null : bv(b);
    }
    case "String":
      return sv(text.trim());
    default:
      return null;
  }
}

function buildMappedParams(
  obj: GhObjectInfo,
  kind: string,
  spec: NodeSpec | undefined,
): Record<string, PinValue> {
  if (kind === "input.float_slider" || kind === "input.int_slider") {
    return buildSliderParams(obj, kind);
  }
  const params: Record<string, PinValue> = {};
  if (!spec) return params;

  for (const pin of spec.inputs) {
    if (pin.pin_type === "Exec") continue;
    const aliases: string[] = [pin.id, pin.name, ...(PIN_ALIASES[pin.id] ?? [])];
    if (pin.pin_type === "Vec3") {
      const v = vecFromObj(obj, aliases);
      if (v) params[pin.id] = vecPin(v.x, v.y, v.z);
      continue;
    }
    if (pin.pin_type === "Plane") {
      const origin = planeOriginOf(obj) ?? vecFromObj(obj, aliases) ?? { x: 0, y: 0, z: 0 };
      const normal = vecFromObj(obj, ["Normal", "PlaneNormal"]) ?? { x: 0, y: 0, z: 1 };
      const xAxis = Math.abs(normal.z) < 0.9 ? { x: 1, y: 0, z: 0 } : { x: 0, y: 1, z: 0 };
      // y = normal × xAxis (kept simple; planes from GH carry origin only here)
      const yAxis = {
        x: normal.y * xAxis.z - normal.z * xAxis.y,
        y: normal.z * xAxis.x - normal.x * xAxis.z,
        z: normal.x * xAxis.y - normal.y * xAxis.x,
      };
      params[pin.id] = {
        kind: "Plane",
        value: { origin, x_axis: xAxis, y_axis: yAxis, normal },
      };
      continue;
    }
    if (["Curve", "Geometry", "CurveList", "GeometryList", "Vec3List", "FloatList"].includes(pin.pin_type)) {
      continue;
    }
    const text = getItemOrParam(obj, aliases);
    if (text !== undefined && text.trim() !== "") {
      const value = pinValueForType(pin.pin_type, text);
      if (value) params[pin.id] = value;
    }
  }

  // Kind-specific corrections (GH semantics -> OpenRhino pins).
  const setNum = (pinId: string, n: number | undefined, asInt = false) => {
    if (n !== undefined && Number.isFinite(n)) {
      params[pinId] = asInt ? iv(Math.round(n)) : fv(n);
    }
  };
  const angleText = () =>
    getItemOrParam(obj, ["Angle", "AngleDeg", "Radians", "TotalAngle"]);
  const planeOrigin = planeOriginOf(obj);
  const setVec = (
    pinId: string,
    v: { x: number; y: number; z: number } | undefined,
  ) => {
    if (v) params[pinId] = vecPin(v.x, v.y, v.z);
  };

  switch (kind) {
    case "solid.box":
    case "solid.chamfer_box":
      setVec("center", planeOrigin);
      break;
    case "solid.cylinder":
    case "solid.cone":
      setVec("base", planeOrigin);
      break;
    case "solid.sphere":
    case "solid.torus":
      setVec("center", planeOrigin);
      break;
    case "solid.extrude":
      setVec("direction", vecFromObj(obj, ["Vector", "Direction", "ExtrusionVector"]));
      if (!params["direction"]) {
        const h = parseFirstNumber(getItemOrParam(obj, ["Height", "Distance"]));
        if (h !== undefined) params["direction"] = vecPin(0, 0, h);
      }
      break;
    case "transform.move":
      setVec("offset", vecFromObj(obj, ["Vector", "Offset", "Displacement", "Translation"]));
      break;
    case "transform.rotate_axis": {
      setNum("angle_deg", (parseFirstNumber(angleText()) ?? 0) * RAD_TO_DEG || undefined);
      setVec("origin", planeOrigin ?? vecFromObj(obj, ["AxisStart", "Start", "Origin"]));
      setVec("axis", vecFromObj(obj, ["Axis", "Direction"]) ?? { x: 0, y: 0, z: 1 });
      break;
    }
    case "transform.rotate_z":
      setNum("angle_deg", (parseFirstNumber(angleText()) ?? 0) * RAD_TO_DEG || undefined);
      setVec("center", planeOrigin);
      break;
    case "transform.twist":
    case "transform.bend":
      setNum("angle_deg", (parseFirstNumber(angleText()) ?? 0) * RAD_TO_DEG || undefined);
      break;
    case "math.sin_cos":
      setNum("angle_deg", (parseFirstNumber(angleText()) ?? 0) * RAD_TO_DEG || undefined);
      break;
    case "transform.polar_array":
      if (angleText() !== undefined) {
        setNum("total_angle_deg", (parseFirstNumber(angleText()) ?? 0) * RAD_TO_DEG);
      }
      setVec("center", planeOrigin);
      break;
    case "transform.scale": {
      const factor = parseFirstNumber(getItemOrParam(obj, ["Factor", "Scale"]));
      if (factor !== undefined) params["factor"] = vecPin(factor, factor, factor);
      setVec("center", planeOrigin);
      break;
    }
    case "transform.mirror":
      setVec("origin", planeOrigin);
      setVec("normal", vecFromObj(obj, ["Normal", "PlaneNormal"]) ?? { x: 0, y: 0, z: 1 });
      break;
    case "transform.linear_array":
      setVec("step", vecFromObj(obj, ["Vector", "Step", "Offset", "Displacement"]));
      break;
    case "list.range": {
      const domainText = getItemOrParam(obj, ["Domain", "Interval", "Range"]);
      if (domainText) {
        const nums = parseNumbers(domainText);
        if (nums.length >= 2) {
          params["start"] = fv(nums[0]);
          params["end"] = fv(nums[1]);
        }
      }
      const steps = parseFirstNumber(getItemOrParam(obj, ["Steps", "StepCount"]));
      if (steps !== undefined) params["count"] = iv(Math.round(steps) + 1);
      break;
    }
    case "list.loft_curve_list":
      if (params["cap"] === undefined) {
        const cap = parseBoolText(getItemOrParam(obj, ["Closed", "Solid", "Cap"]));
        if (cap !== undefined) params["cap"] = bv(cap);
      }
      break;
    case "output.viewport":
    case "output.nurbs_brep": {
      const namePin = params["name"];
      if (namePin?.kind === "String") {
        const nk = normKey(namePin.value);
        if (nk === normKey(obj.typeName) || nk === normKey(obj.name)) delete params["name"];
      }
      break;
    }
    default:
      break;
  }
  return params;
}

function buildUnmappedParams(obj: GhObjectInfo): Record<string, PinValue> {
  const params: Record<string, PinValue> = {};
  const skipKeys = new Set(
    ["InstanceGuid", "ID_Guid", "IDGuid", "Name", "NickName", "Type", "LibGuid", "Guid"].map(normKey),
  );
  const addParam = (key: string, text: string) => {
    const pinId = slugifyPinId(key, "value");
    if (params[pinId] !== undefined) return;
    const trimmed = text.trim();
    if (trimmed === "") return;
    const bool = parseBoolText(trimmed);
    const isBoolWord = /^(true|false|yes|no|on|off)$/i.test(trimmed);
    const num = parseFirstNumber(trimmed);
    const isNumeric = num !== undefined && /^[-+]?[\d.eE+-]+$/.test(trimmed);
    if (isBoolWord && bool !== undefined) params[pinId] = bv(bool);
    else if (isNumeric && num !== undefined) params[pinId] = fv(num);
    else params[pinId] = sv(trimmed.slice(0, 200));
  };
  for (const [key, values] of obj.items) {
    if (skipKeys.has(normKey(key))) continue;
    if (values.length > 0) addParam(key, values[0]);
  }
  for (const param of obj.params) {
    const text = paramScalarText(param);
    if (text !== undefined && text.trim() !== "") {
      addParam(param.name || param.nickName || param.typeName, text);
    }
  }
  return params;
}

/* ------------------------------------------------------------------ */
/* Wire resolution                                                     */
/* ------------------------------------------------------------------ */

function pinTypesCompatible(a: PinType, b: PinType): boolean {
  if (a === b) return true;
  if (a === "Exec" || b === "Exec") return false;
  const numeric: PinType[] = ["Float", "Int"];
  if (numeric.includes(a) && numeric.includes(b)) return true;
  const listBase: Record<string, PinType> = {
    FloatList: "Float",
    CurveList: "Curve",
    GeometryList: "Geometry",
    Vec3List: "Vec3",
  };
  if (listBase[a] === b || listBase[b] === a) return true;
  return false;
}

interface PinLists {
  inputs: GhParamInfo[];
  outputs: GhParamInfo[];
}

function pinListsFor(obj: GhObjectInfo): PinLists {
  const inputs = obj.params.filter((p) => p.direction === "Input" || p.sources.length > 0);
  const outputs = obj.params.filter((p) => p.direction === "Output");
  return { inputs, outputs: outputs.length > 0 ? outputs : obj.params.filter((p) => p.direction !== "Input" && p.sources.length === 0) };
}

function uniquePinId(base: string, used: Set<string>, fallback: string): string {
  let candidate = slugifyPinId(base, fallback);
  let suffix = 2;
  while (used.has(candidate)) {
    candidate = `${slugifyPinId(base, fallback)}_${suffix}`;
    suffix++;
  }
  used.add(candidate);
  return candidate;
}

function matchPinByName<T extends { id: string; name: string }>(
  pins: readonly T[],
  paramName: string,
): T | undefined {
  const wanted = normKey(paramName);
  if (!wanted) return undefined;
  return pins.find((p) => normKey(p.id) === wanted || normKey(p.name) === wanted);
}

/* ------------------------------------------------------------------ */
/* Graph builder                                                       */
/* ------------------------------------------------------------------ */

const catalogCache = new Map<string, NodeSpec>();

function specMapFor(options?: GhImportOptions): Map<string, NodeSpec> {
  if (options?.catalog) return new Map(options.catalog.map((s) => [s.kind, s]));
  if (catalogCache.size === 0) {
    for (const spec of buildCatalog()) catalogCache.set(spec.kind, spec);
  }
  return catalogCache;
}

function findDocumentName(root: XNode): { name?: string; description?: string } {
  let name: string | undefined;
  let description: string | undefined;
  const walk = (node: XNode, depth: number) => {
    if (name && description) return;
    for (const child of node.children) {
      const tag = child.tag.toLowerCase();
      if (tag === "item" && depth > 0) {
        const key = normKey(getAttrCI(child, ["name", "id"]) ?? "");
        const text = textContent(child).trim();
        if (key === "name" && !name && text) name = text;
        if (key === "description" && !description && text) description = text;
      }
      if (!OBJECT_TAGS.has(tag)) walk(child, depth + (OBJECT_TAGS.has(tag) ? 0 : 1));
      if (name && description) return;
    }
  };
  walk(root, 0);
  return { name, description };
}

interface WireCandidate {
  sourceGuid: string;
  targetGuid: string;
  targetParam?: GhParamInfo;
  sourceParam?: GhParamInfo;
  sourceIndex?: number;
  targetIndex?: number;
}

function buildGraphFromRoot(
  root: XNode,
  options: GhImportOptions | undefined,
  format: GhImportFormat,
): GhImportResult {
  const warnings: string[] = [];
  const specByKind = specMapFor(options);
  const objectElements = findObjectElements(root);
  const objects = objectElements.map((el, i) => extractObjectInfo(el, i));

  const groupObjects: GhObjectInfo[] = [];
  const componentObjects: GhObjectInfo[] = [];
  for (const obj of objects) {
    if (isGroupObject(obj)) groupObjects.push(obj);
    else componentObjects.push(obj);
  }

  // GUID -> object / param resolution tables.
  const objectByGuid = new Map<string, GhObjectInfo>();
  for (const obj of objects) {
    const key = cleanGuid(obj.instanceGuid).toLowerCase();
    if (!key) continue;
    if (objectByGuid.has(key)) {
      warnings.push(`Duplicate Grasshopper InstanceGuid '${obj.instanceGuid}' — keeping the first object.`);
      continue;
    }
    objectByGuid.set(key, obj);
  }
  const paramOwnerByGuid = new Map<string, { obj: GhObjectInfo; param: GhParamInfo }>();
  for (const obj of componentObjects) {
    for (const param of obj.params) {
      const key = cleanGuid(param.guid).toLowerCase();
      if (key && !paramOwnerByGuid.has(key)) paramOwnerByGuid.set(key, { obj, param });
    }
  }

  // Create nodes.
  const nodes: NodeInstance[] = [];
  const nodeIdByGuid = new Map<string, string>();
  const usedNodeIds = new Set<string>();
  const kindByNodeId = new Map<string, string>();
  const pinListsByNodeId = new Map<string, PinLists>();
  const unmappedPinsByNodeId = new Map<string, { inputs: Map<string, string>; outputs: Map<string, string> }>();
  let mappedCount = 0;
  let unmappedCount = 0;

  for (const obj of componentObjects) {
    const { kind, mapped } = chooseKind(obj);
    const guidKey = cleanGuid(obj.instanceGuid).toLowerCase();
    let nodeId = sanitizeNodeId(obj.instanceGuid, `gh_obj_${obj.index + 1}`);
    if (guidKey && nodeIdByGuid.has(guidKey)) {
      nodeId = `gh_obj_${obj.index + 1}`;
    }
    let suffix = 2;
    const baseId = nodeId;
    while (usedNodeIds.has(nodeId)) {
      nodeId = `${baseId}_${suffix}`;
      suffix++;
    }
    usedNodeIds.add(nodeId);
    if (guidKey) nodeIdByGuid.set(guidKey, nodeId);

    const spec = mapped ? specByKind.get(kind) : undefined;
    const params = mapped ? buildMappedParams(obj, kind, spec) : buildUnmappedParams(obj);
    let label: string | null;
    if (kind === "input.float_slider" || kind === "input.int_slider") {
      label = sliderLabel(obj);
    } else if (!mapped) {
      label = readableGhLabel(obj);
      const typeRef = obj.componentGuid || lastTypeSegment(obj.typeName);
      warnings.push(
        `Unmapped Grasshopper component '${readableGhLabel(obj)}' (${typeRef}) preserved as '${GH_UNMAPPED_KIND}'.`,
      );
    } else {
      label = readableGhLabel(obj);
      // Only keep an explicit label when it differs from the bare kind title
      // the canvas would synthesize anyway — keeping it is harmless and
      // preserves GH instance names like "BaseRadius".
    }
    if (mapped) mappedCount++;
    else unmappedCount++;

    const node: NodeInstance = {
      id: nodeId,
      kind,
      position: obj.bounds ? [obj.bounds.x, obj.bounds.y] : [0, 0],
      params,
      label: label ?? null,
    };
    nodes.push(node);
    kindByNodeId.set(nodeId, kind);
    const lists = pinListsFor(obj);
    pinListsByNodeId.set(nodeId, lists);
    if (!mapped) {
      const usedIn = new Set<string>();
      const usedOut = new Set<string>();
      const inputs = new Map<string, string>();
      const outputs = new Map<string, string>();
      lists.inputs.forEach((p, i) => {
        const pinId = uniquePinId(p.name || p.nickName, usedIn, `in_${i}`);
        inputs.set(pinId, pinId);
      });
      lists.outputs.forEach((p, i) => {
        const pinId = uniquePinId(p.name || p.nickName, usedOut, `out_${i}`);
        outputs.set(pinId, pinId);
      });
      unmappedPinsByNodeId.set(nodeId, { inputs, outputs });
    }
  }

  const nodeByGuidObject = (guid: string): { obj: GhObjectInfo; nodeId: string } | undefined => {
    const obj = objectByGuid.get(cleanGuid(guid).toLowerCase());
    if (!obj) return undefined;
    const nodeId = nodeIdByGuid.get(cleanGuid(obj.instanceGuid).toLowerCase());
    return nodeId ? { obj, nodeId } : undefined;
  };

  // Collect wire candidates from param Sources + definition-level Wire elements.
  const candidates: WireCandidate[] = [];
  for (const obj of componentObjects) {
    const targetNodeId = nodeIdByGuid.get(cleanGuid(obj.instanceGuid).toLowerCase());
    if (!targetNodeId) continue;
    for (const param of obj.params) {
      if (param.direction === "Output") continue;
      for (const sourceGuid of param.sources) {
        candidates.push({
          sourceGuid,
          targetGuid: obj.instanceGuid,
          targetParam: param,
        });
      }
    }
  }
  const wireElements: XNode[] = [];
  const collectWires = (node: XNode) => {
    for (const child of node.children) {
      const tag = child.tag.toLowerCase();
      if (tag === "wire" || tag === "connection" || tag === "link") {
        wireElements.push(child);
        continue;
      }
      if (isGroupElementTag(child.tag)) continue;
      collectWires(child);
    }
  };
  collectWires(root);
  for (const el of wireElements) {
    const items = collectItems(el, { skipParams: false, skipNestedObjects: false });
    const lookup = itemLookup(items);
    const fromGuid =
      getAttrCI(el, ["From", "Source", "SourceGuid", "FromGuid", "Origin"]) ??
      getNamedValue(lookup, ["From", "Source", "SourceGuid", "FromGuid"]);
    const toGuid =
      getAttrCI(el, ["To", "Target", "TargetGuid", "ToGuid", "Destination"]) ??
      getNamedValue(lookup, ["To", "Target", "TargetGuid", "ToGuid"]);
    if (!fromGuid || !toGuid) continue;
    candidates.push({
      sourceGuid: cleanGuid(fromGuid),
      targetGuid: cleanGuid(toGuid),
      sourceIndex: parseFirstNumber(
        getAttrCI(el, ["SourceIndex", "FromIndex", "OutputIndex"]) ??
          getNamedValue(lookup, ["SourceIndex", "FromIndex"]),
      ),
      targetIndex: parseFirstNumber(
        getAttrCI(el, ["TargetIndex", "ToIndex", "InputIndex"]) ??
          getNamedValue(lookup, ["TargetIndex", "ToIndex"]),
      ),
    });
  }

  const wires: Wire[] = [];
  const wireKeys = new Set<string>();
  let wireSeq = 0;

  const resolveSourcePin = (
    sourceNodeId: string,
    sourceObj: GhObjectInfo,
    sourceParam: GhParamInfo | undefined,
    sourceIndex: number | undefined,
  ): string | undefined => {
    const kind = kindByNodeId.get(sourceNodeId) ?? "";
    const spec = specByKind.get(kind);
    const lists = pinListsByNodeId.get(sourceNodeId);
    if (spec) {
      const outputs = spec.outputs.filter((p) => p.pin_type !== "Exec");
      let pin = sourceParam ? matchPinByName(outputs, sourceParam.name || sourceParam.nickName) : undefined;
      if (!pin && sourceParam && lists) {
        const idx = lists.outputs.indexOf(sourceParam);
        if (idx >= 0) pin = outputs[idx];
      }
      if (!pin && sourceIndex !== undefined) pin = outputs[Math.trunc(sourceIndex)];
      return (pin ?? outputs[0])?.id;
    }
    const unmapped = unmappedPinsByNodeId.get(sourceNodeId);
    if (sourceParam && lists && unmapped) {
      const idx = lists.outputs.indexOf(sourceParam);
      const pinId = idx >= 0 ? [...unmapped.outputs.values()][idx] : undefined;
      if (pinId) return pinId;
      const named = uniquePinId(sourceParam.name || sourceParam.nickName, new Set<string>(), "out_0");
      const byName = [...unmapped.outputs.keys()].find((k) => normKey(k) === normKey(named));
      if (byName) return byName;
    }
    if (unmapped && unmapped.outputs.size > 0) {
      const idx = sourceIndex !== undefined ? Math.trunc(sourceIndex) : 0;
      return [...unmapped.outputs.values()][idx] ?? [...unmapped.outputs.values()][0];
    }
    void sourceObj;
    return undefined;
  };

  const resolveTargetPin = (
    targetNodeId: string,
    targetParam: GhParamInfo | undefined,
    targetIndex: number | undefined,
  ): string | undefined => {
    const kind = kindByNodeId.get(targetNodeId) ?? "";
    const spec = specByKind.get(kind);
    const lists = pinListsByNodeId.get(targetNodeId);
    if (spec) {
      const inputs = spec.inputs.filter((p) => p.pin_type !== "Exec");
      let pin = targetParam ? matchPinByName(inputs, targetParam.name || targetParam.nickName) : undefined;
      if (!pin && targetParam && lists) {
        const idx = lists.inputs.indexOf(targetParam);
        if (idx >= 0) pin = inputs[idx];
      }
      if (!pin && targetIndex !== undefined) pin = inputs[Math.trunc(targetIndex)];
      return (pin ?? inputs[0])?.id;
    }
    const unmapped = unmappedPinsByNodeId.get(targetNodeId);
    if (targetParam && lists && unmapped) {
      const idx = lists.inputs.indexOf(targetParam);
      const pinId = idx >= 0 ? [...unmapped.inputs.values()][idx] : undefined;
      if (pinId) return pinId;
    }
    if (unmapped && unmapped.inputs.size > 0) {
      const idx = targetIndex !== undefined ? Math.trunc(targetIndex) : 0;
      return [...unmapped.inputs.values()][idx] ?? [...unmapped.inputs.values()][0];
    }
    return undefined;
  };

  for (const candidate of candidates) {
    // Resolve source (param GUID wins, then object GUID).
    let sourceNodeId: string | undefined;
    let sourceObj: GhObjectInfo | undefined;
    let sourceParam: GhParamInfo | undefined;
    const sourceKey = cleanGuid(candidate.sourceGuid).toLowerCase();
    const paramOwner = paramOwnerByGuid.get(sourceKey);
    if (paramOwner) {
      sourceObj = paramOwner.obj;
      sourceParam = paramOwner.param;
      sourceNodeId = nodeIdByGuid.get(cleanGuid(sourceObj.instanceGuid).toLowerCase());
      // Only treat the param as an output when it is not an input param.
      if (sourceParam.direction === "Input") sourceParam = undefined;
    }
    if (!sourceNodeId) {
      const resolved = nodeByGuidObject(candidate.sourceGuid);
      sourceObj = resolved?.obj;
      sourceNodeId = resolved?.nodeId;
    }
    // Resolve target.
    let targetNodeId: string | undefined;
    let targetParam = candidate.targetParam;
    const targetParamOwner = paramOwnerByGuid.get(cleanGuid(candidate.targetGuid).toLowerCase());
    if (targetParamOwner && !targetParam) {
      targetParam = targetParamOwner.param;
      targetNodeId = nodeIdByGuid.get(cleanGuid(targetParamOwner.obj.instanceGuid).toLowerCase());
    }
    if (!targetNodeId) {
      targetNodeId = nodeByGuidObject(candidate.targetGuid)?.nodeId;
    }
    if (!sourceNodeId || !targetNodeId) {
      warnings.push(
        `Skipped Grasshopper wire: unresolved source '${candidate.sourceGuid}' or target '${candidate.targetGuid}'.`,
      );
      continue;
    }
    if (sourceNodeId === targetNodeId) {
      warnings.push(`Skipped Grasshopper self-wire on node '${sourceNodeId}'.`);
      continue;
    }
    const fromPin = sourceObj
      ? resolveSourcePin(sourceNodeId, sourceObj, sourceParam, candidate.sourceIndex)
      : undefined;
    const toPin = resolveTargetPin(targetNodeId, targetParam, candidate.targetIndex);
    if (!fromPin || !toPin) {
      warnings.push(`Skipped Grasshopper wire ${sourceNodeId} -> ${targetNodeId}: no mappable pins.`);
      continue;
    }
    // Type compatibility for mapped endpoints.
    const fromSpec = specByKind.get(kindByNodeId.get(sourceNodeId) ?? "");
    const toSpec = specByKind.get(kindByNodeId.get(targetNodeId) ?? "");
    const fromType = fromSpec?.outputs.find((p) => p.id === fromPin)?.pin_type;
    const toType = toSpec?.inputs.find((p) => p.id === toPin)?.pin_type;
    if (fromType && toType && !pinTypesCompatible(fromType, toType)) {
      warnings.push(
        `Skipped Grasshopper wire ${sourceNodeId}.${fromPin} (${fromType}) -> ${targetNodeId}.${toPin} (${toType}): incompatible pin types.`,
      );
      continue;
    }
    const key = `${sourceNodeId}\0${fromPin}\0${targetNodeId}\0${toPin}`;
    if (wireKeys.has(key)) continue;
    wireKeys.add(key);
    wireSeq++;
    wires.push({
      id: `gh_wire_${wireSeq}`,
      from_node: sourceNodeId,
      from_pin: fromPin,
      to_node: targetNodeId,
      to_pin: toPin,
    });
  }

  // Positions: keep GH bounds when present; DAG-layout the rest.
  const heightOf = (node: NodeInstance) =>
    estimateNodeHeightForLayout(node, specByKind.get(node.kind));
  const bounded = new Map<string, GhObjectInfo["bounds"]>(
    componentObjects.flatMap((obj) => {
      const nodeId = nodeIdByGuid.get(cleanGuid(obj.instanceGuid).toLowerCase());
      return nodeId && obj.bounds ? [[nodeId, obj.bounds] as const] : [];
    }),
  );
  if (nodes.length > 0 && bounded.size < nodes.length) {
    const layoutNodes = nodes.map((n) =>
      bounded.has(n.id) ? n : { ...n, position: [0, 0] as [number, number] },
    );
    const positions = dagHierarchicalLayout(layoutNodes, wires, {
      heights: new Map(nodes.map((n) => [n.id, heightOf(n)])),
    });
    for (const node of nodes) {
      if (bounded.has(node.id)) continue;
      const pos = positions.get(node.id);
      if (pos) node.position = pos;
    }
  }

  // Auto-wire event.on_build + output for terminal geometry.
  const existingEvent = nodes.find((n) => n.kind === GH_EVENT_KIND);
  const existingOutputs = nodes.filter(
    (n) => n.kind === GH_VIEWPORT_KIND || n.kind === GH_CURVE_PREVIEW_KIND || n.kind === "output.nurbs_brep",
  );
  const usedAsSource = new Set(wires.map((w) => w.from_node));
  const terminals: Array<{ node: NodeInstance; pinId: string; pinType: PinType }> = [];
  for (const node of nodes) {
    if (
      node.kind === GH_EVENT_KIND ||
      node.kind === GH_VIEWPORT_KIND ||
      node.kind === GH_CURVE_PREVIEW_KIND ||
      node.kind === "output.nurbs_brep" ||
      node.kind === "output.export_step" ||
      usedAsSource.has(node.id)
    ) {
      continue;
    }
    const spec = specByKind.get(node.kind);
    if (!spec) continue;
    const pin = spec.outputs.find(
      (p) =>
        p.pin_type === "Geometry" ||
        p.pin_type === "Curve" ||
        p.pin_type === "GeometryList" ||
        p.pin_type === "CurveList",
    );
    if (pin) terminals.push({ node, pinId: pin.id, pinType: pin.pin_type });
  }

  const minX = nodes.length > 0 ? Math.min(...nodes.map((n) => n.position[0])) : 120;
  const minY = nodes.length > 0 ? Math.min(...nodes.map((n) => n.position[1])) : 160;
  const maxX =
    nodes.length > 0
      ? Math.max(...nodes.map((n) => n.position[0] + GH_NODE_WIDTH))
      : 120;

  let eventNode = existingEvent;
  const ensureEvent = (): NodeInstance => {
    if (eventNode) return eventNode;
    eventNode = {
      id: "gh_event_on_build",
      kind: GH_EVENT_KIND,
      position: [Math.max(16, minX - 320), minY],
      params: {},
      label: "Begin Build",
    };
    nodes.unshift(eventNode);
    usedNodeIds.add(eventNode.id);
    return eventNode;
  };

  const addWire = (
    fromNode: string,
    fromPin: string,
    toNode: string,
    toPin: string,
  ): boolean => {
    const key = `${fromNode}\0${fromPin}\0${toNode}\0${toPin}`;
    if (wireKeys.has(key)) return false;
    wireKeys.add(key);
    wireSeq++;
    wires.push({ id: `gh_wire_${wireSeq}`, from_node: fromNode, from_pin: fromPin, to_node: toNode, to_pin: toPin });
    return true;
  };

  const execInputWired = (nodeId: string) =>
    wires.some((w) => w.to_node === nodeId && w.to_pin === "exec");

  const outputNodes: NodeInstance[] = [...existingOutputs];
  if (terminals.length > 0) {
    ensureEvent();
    let createdY = minY;
    terminals.forEach((terminal, idx) => {
      let outputNode = outputNodes[idx];
      const wantsCurve =
        terminal.pinType === "Curve" || terminal.pinType === "CurveList";
      if (!outputNode) {
        const kind = wantsCurve ? GH_CURVE_PREVIEW_KIND : GH_VIEWPORT_KIND;
        let outId = `gh_output_${idx + 1}`;
        let suffix = 2;
        while (usedNodeIds.has(outId)) {
          outId = `gh_output_${idx + 1}_${suffix}`;
          suffix++;
        }
        usedNodeIds.add(outId);
        outputNode = {
          id: outId,
          kind,
          position: [maxX + 320, createdY],
          params:
            kind === GH_VIEWPORT_KIND
              ? { name: sv(terminal.node.label?.trim() || terminal.node.kind) }
              : {},
          label: kind === GH_VIEWPORT_KIND ? "Preview Geometry" : "Preview Curve",
        };
        createdY += 220;
        nodes.push(outputNode);
        outputNodes.push(outputNode);
      }
      const geometryPin = wantsCurve ? "curve" : "geometry";
      if (
        !wires.some((w) => w.to_node === outputNode.id && w.to_pin === geometryPin)
      ) {
        addWire(terminal.node.id, terminal.pinId, outputNode.id, geometryPin);
      }
    });
  } else if (existingOutputs.length > 0) {
    ensureEvent();
  } else if (nodes.length > 0) {
    ensureEvent();
    warnings.push("Grasshopper graph has no terminal geometry to preview; added event.on_build only.");
  } else {
    ensureEvent();
    warnings.push("Grasshopper file contained no components; created an empty graph with event.on_build.");
  }

  if (eventNode && outputNodes.length > 0) {
    let execSource: NodeInstance | undefined = eventNode;
    for (const outputNode of outputNodes) {
      if (!execInputWired(outputNode.id) && execSource) {
        addWire(execSource.id, "exec", outputNode.id, "exec");
      }
      if (specByKind.get(outputNode.kind)?.outputs.some((p) => p.id === "exec")) {
        execSource = outputNode;
      }
    }
  }

  // Comment groups from GH_Group / Scribble objects.
  const commentGroups: GhImportCommentGroup[] = [];
  groupObjects.forEach((obj, gi) => {
    const memberGuids: string[] = [];
    for (const key of ["IDs", "ID", "Guids", "GUIDs", "Members", "NodeIDs", "ObjectIDs", "Objects"]) {
      const values = obj.items.get(key) ?? [];
      for (const v of values) memberGuids.push(...parseGuidList(v));
      const single = obj.lookup.get(normKey(key));
      if (single) memberGuids.push(...parseGuidList(single));
    }
    const attrIds = getAttrCI(obj.element, ["IDs", "Members", "NodeIDs", "Guids"]);
    if (attrIds) memberGuids.push(...parseGuidList(attrIds));
    const memberNodeIds: string[] = [];
    for (const guid of memberGuids) {
      const nodeId = nodeIdByGuid.get(cleanGuid(guid).toLowerCase());
      if (nodeId && !memberNodeIds.includes(nodeId)) memberNodeIds.push(nodeId);
    }
    const labelText =
      getNamedValue(obj.lookup, ["Name", "GroupName", "Label", "Text", "Content"]) ??
      obj.name ??
      "Group";
    let id = sanitizeNodeId(obj.instanceGuid, `gh_group_${gi + 1}`);
    let suffix = 2;
    const base = id;
    while (commentGroups.some((g) => g.id === id)) {
      id = `${base}_${suffix}`;
      suffix++;
    }
    const memberNodes = memberNodeIds
      .map((nodeId) => nodes.find((n) => n.id === nodeId))
      .filter((n): n is NodeInstance => Boolean(n));
    let x = 48;
    let y = 48;
    let width = 320;
    let height = 200;
    if (memberNodes.length > 0) {
      const padding = 16;
      const header = 28;
      x = Math.min(...memberNodes.map((n) => n.position[0])) - padding;
      y = Math.min(...memberNodes.map((n) => n.position[1])) - padding - header;
      const right = Math.max(...memberNodes.map((n) => n.position[0] + GH_NODE_WIDTH)) + padding;
      const bottom =
        Math.max(...memberNodes.map((n) => n.position[1] + heightOf(n))) + padding;
      width = right - x;
      height = bottom - y;
    } else {
      warnings.push(
        `Grasshopper group '${labelText}' references no imported nodes; placed with default bounds.`,
      );
    }
    const colourText = getNamedValue(obj.lookup, ["Colour", "Color", "ColourArgb"]);
    let color = "#f0c438";
    if (colourText) {
      const hexMatch = colourText.match(/#?([0-9a-fA-F]{6,8})/);
      if (hexMatch) {
        const hex = hexMatch[1];
        color = `#${hex.length === 8 ? hex.slice(2) : hex}`;
      }
    }
    commentGroups.push({
      id,
      label: labelText.trim() || "Group",
      nodeIds: memberNodeIds,
      x,
      y,
      width,
      height,
      color,
    });
  });

  const docInfo = findDocumentName(root);
  const sourceStem = options?.sourceName
    ? options.sourceName.replace(/\.[^.]+$/, "").trim()
    : "";
  const graphName =
    options?.name?.trim() ||
    (sourceStem && normKey(sourceStem) !== "definition" ? sourceStem : "") ||
    (docInfo.name && normKey(docInfo.name) !== "definition" ? docInfo.name : "") ||
    docInfo.name ||
    sourceStem ||
    "Imported Grasshopper";

  return {
    graph: {
      version: "1.0",
      name: graphName,
      description: docInfo.description ?? "",
      nodes,
      wires,
    },
    commentGroups,
    warnings,
    mappedCount,
    unmappedCount,
    format,
    sourceName: options?.sourceName,
  };
}

/* ------------------------------------------------------------------ */
/* Pure-JS gzip / DEFLATE decoder                                      */
/* ------------------------------------------------------------------ */

class BitReader {
  private bytePos = 0;
  private bitBuf = 0;
  private bitCount = 0;
  constructor(private readonly bytes: Uint8Array) {}
  readBits(count: number): number {
    while (this.bitCount < count) {
      if (this.bytePos >= this.bytes.length) throw new Error("Unexpected end of DEFLATE stream");
      this.bitBuf |= this.bytes[this.bytePos] << this.bitCount;
      this.bytePos++;
      this.bitCount += 8;
    }
    const value = this.bitBuf & ((1 << count) - 1);
    this.bitBuf >>>= count;
    this.bitCount -= count;
    return value;
  }
  alignToByte(): void {
    const drop = this.bitCount % 8;
    this.bitBuf >>>= drop;
    this.bitCount -= drop;
  }
  readByteAligned(): number {
    this.alignToByte();
    return this.readBits(8);
  }
  get position(): number {
    return this.bytePos;
  }
}

interface HuffmanTable {
  map: Map<string, number>;
  maxLength: number;
}

function buildHuffman(lengths: readonly number[]): HuffmanTable {
  const maxLength = Math.max(0, ...lengths);
  const blCount = new Array<number>(maxLength + 1).fill(0);
  for (const len of lengths) if (len > 0) blCount[len]++;
  const nextCode = new Array<number>(maxLength + 1).fill(0);
  let code = 0;
  for (let bits = 1; bits <= maxLength; bits++) {
    code = (code + (blCount[bits - 1] ?? 0)) << 1;
    nextCode[bits] = code;
  }
  const map = new Map<string, number>();
  lengths.forEach((len, symbol) => {
    if (len === 0) return;
    const value = nextCode[len]++;
    let bits = "";
    for (let b = len - 1; b >= 0; b--) bits += ((value >> b) & 1).toString();
    map.set(`${len}:${bits}`, symbol);
  });
  return { map, maxLength };
}

function decodeSymbol(reader: BitReader, table: HuffmanTable): number {
  let bits = "";
  for (let len = 1; len <= table.maxLength; len++) {
    bits += reader.readBits(1).toString();
    const symbol = table.map.get(`${len}:${bits}`);
    if (symbol !== undefined) return symbol;
  }
  throw new Error("Invalid Huffman code in DEFLATE stream");
}

const LENGTH_BASE = [
  3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115, 131, 163,
  195, 227, 258,
];
const LENGTH_EXTRA = [
  0, 0, 0, 0, 0, 0, 0, 0, 1, 1, 1, 1, 2, 2, 2, 2, 3, 3, 3, 3, 4, 4, 4, 4, 5, 5, 5, 5, 0,
];
const DIST_BASE = [1, 2, 3, 4, 5, 7, 9, 13, 17, 25, 33, 49, 65, 97, 129, 193, 257, 385, 513, 769, 1025, 1537, 2049, 3073, 4097, 6145, 8193, 12289, 16385, 24577];
const DIST_EXTRA = [
  0, 0, 0, 0, 1, 1, 2, 2, 3, 3, 4, 4, 5, 5, 6, 6, 7, 7, 8, 8, 9, 9, 10, 10, 11, 11, 12, 12, 13, 13,
];

function inflateRaw(data: Uint8Array): Uint8Array {
  const reader = new BitReader(data);
  const out: number[] = [];
  let finalBlock = false;
  while (!finalBlock) {
    finalBlock = reader.readBits(1) === 1;
    const blockType = reader.readBits(2);
    if (blockType === 0) {
      reader.alignToByte();
      const len = reader.readBits(16);
      void reader.readBits(16); // NLEN
      for (let i = 0; i < len; i++) out.push(reader.readByteAligned());
      continue;
    }
    if (blockType === 3) throw new Error("Invalid DEFLATE block type");
    let litTable: HuffmanTable;
    let distTable: HuffmanTable;
    if (blockType === 1) {
      const litLengths = new Array<number>(288).fill(8);
      for (let i = 144; i <= 255; i++) litLengths[i] = 9;
      for (let i = 256; i <= 279; i++) litLengths[i] = 7;
      litTable = buildHuffman(litLengths);
      distTable = buildHuffman(new Array<number>(32).fill(5));
    } else {
      const hlit = reader.readBits(5) + 257;
      const hdist = reader.readBits(5) + 1;
      const hclen = reader.readBits(4) + 4;
      const order = [16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15];
      const codeLengths = new Array<number>(19).fill(0);
      for (let i = 0; i < hclen; i++) codeLengths[order[i]] = reader.readBits(3);
      const codeTable = buildHuffman(codeLengths);
      const lengths: number[] = [];
      while (lengths.length < hlit + hdist) {
        const symbol = decodeSymbol(reader, codeTable);
        if (symbol < 16) {
          lengths.push(symbol);
        } else if (symbol === 16) {
          const repeat = 3 + reader.readBits(2);
          const prev = lengths[lengths.length - 1] ?? 0;
          for (let i = 0; i < repeat; i++) lengths.push(prev);
        } else if (symbol === 17) {
          const repeat = 3 + reader.readBits(3);
          for (let i = 0; i < repeat; i++) lengths.push(0);
        } else {
          const repeat = 11 + reader.readBits(7);
          for (let i = 0; i < repeat; i++) lengths.push(0);
        }
      }
      litTable = buildHuffman(lengths.slice(0, hlit));
      distTable = buildHuffman(lengths.slice(hlit, hlit + hdist));
    }
    for (;;) {
      const symbol = decodeSymbol(reader, litTable);
      if (symbol === 256) break;
      if (symbol < 256) {
        out.push(symbol);
        continue;
      }
      const lengthIndex = symbol - 257;
      if (lengthIndex < 0 || lengthIndex >= LENGTH_BASE.length) {
        throw new Error("Invalid DEFLATE length symbol");
      }
      let length = LENGTH_BASE[lengthIndex];
      const lengthExtra = LENGTH_EXTRA[lengthIndex];
      if (lengthExtra > 0) length += reader.readBits(lengthExtra);
      const distSymbol = decodeSymbol(reader, distTable);
      if (distSymbol >= DIST_BASE.length) throw new Error("Invalid DEFLATE distance symbol");
      let distance = DIST_BASE[distSymbol];
      const distExtra = DIST_EXTRA[distSymbol];
      if (distExtra > 0) distance += reader.readBits(distExtra);
      if (distance > out.length) throw new Error("DEFLATE distance beyond output");
      const copyStart = out.length - distance;
      for (let i = 0; i < length; i++) out.push(out[copyStart + i]);
    }
  }
  return Uint8Array.from(out);
}

/** Synchronous pure-JS gzip decoder (works in browser and Node/Vitest). */
export function decompressGzipSync(bytes: Uint8Array): Uint8Array {
  if (bytes.length < 18 || bytes[0] !== 0x1f || bytes[1] !== 0x8b || bytes[2] !== 8) {
    throw new Error("Not a gzip stream (bad magic/method)");
  }
  const flags = bytes[3];
  let pos = 10;
  if (flags & 0x04) {
    // FEXTRA
    if (pos + 2 > bytes.length) throw new Error("Truncated gzip header");
    const xlen = bytes[pos] | (bytes[pos + 1] << 8);
    pos += 2 + xlen;
  }
  if (flags & 0x08) {
    while (pos < bytes.length && bytes[pos] !== 0) pos++;
    pos++;
  }
  if (flags & 0x10) {
    while (pos < bytes.length && bytes[pos] !== 0) pos++;
    pos++;
  }
  if (flags & 0x02) pos += 2; // FHCRC
  if (pos > bytes.length) throw new Error("Truncated gzip header");
  return inflateRaw(bytes.slice(pos));
}

async function tryDecompressionStream(bytes: Uint8Array): Promise<Uint8Array | null> {
  const globalRecord = globalThis as unknown as Record<string, unknown>;
  const DS = globalRecord["DecompressionStream"] as
    | (new (format: string) => unknown)
    | undefined;
  if (!DS || typeof Blob === "undefined" || typeof Response === "undefined") return null;
  try {
    const blob = new Blob([bytes as BlobPart]);
    if (!blob.stream) return null;
    const stream = blob.stream().pipeThrough(
      new DS("gzip") as unknown as TransformStream<BlobPart, BlobPart>,
    );
    const buffer = await new Response(stream).arrayBuffer();
    return new Uint8Array(buffer);
  } catch {
    return null;
  }
}

/** Async gzip decoder: DecompressionStream where available, pure-JS fallback. */
export async function decompressGzip(bytes: Uint8Array): Promise<Uint8Array> {
  if (bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b) {
    const viaStream = await tryDecompressionStream(bytes);
    if (viaStream) return viaStream;
  }
  return decompressGzipSync(bytes);
}

function isGzip(bytes: Uint8Array): boolean {
  return bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b;
}

/* ------------------------------------------------------------------ */
/* Binary GH_Archive chunk parser (.gh after gunzip)                   */
/* ------------------------------------------------------------------ */

interface BinItem {
  name: string;
  index: number;
  type: number;
  text: string;
}

interface BinChunk {
  name: string;
  index: number;
  items: BinItem[];
  chunks: BinChunk[];
}

class BinReader {
  private pos = 0;
  private readonly view: DataView;
  constructor(private readonly bytes: Uint8Array) {
    this.view = new DataView(bytes.buffer, bytes.byteOffset, bytes.byteLength);
  }
  get done(): boolean {
    return this.pos >= this.bytes.length;
  }
  byte(): number {
    const v = this.view.getUint8(this.pos);
    this.pos += 1;
    return v;
  }
  bytesOut(count: number): Uint8Array {
    const out = this.bytes.slice(this.pos, this.pos + count);
    this.pos += count;
    return out;
  }
  i16(): number {
    const v = this.view.getInt16(this.pos, true);
    this.pos += 2;
    return v;
  }
  u16(): number {
    const v = this.view.getUint16(this.pos, true);
    this.pos += 2;
    return v;
  }
  i32(): number {
    const v = this.view.getInt32(this.pos, true);
    this.pos += 4;
    return v;
  }
  u32(): number {
    const v = this.view.getUint32(this.pos, true);
    this.pos += 4;
    return v;
  }
  i64(): number {
    const v = this.view.getBigInt64(this.pos, true);
    this.pos += 8;
    return Number(v);
  }
  u64(): number {
    const v = this.view.getBigUint64(this.pos, true);
    this.pos += 8;
    return Number(v);
  }
  f32(): number {
    const v = this.view.getFloat32(this.pos, true);
    this.pos += 4;
    return v;
  }
  f64(): number {
    const v = this.view.getFloat64(this.pos, true);
    this.pos += 8;
    return v;
  }
  string7(): string {
    let length = 0;
    let shift = 0;
    for (;;) {
      const b = this.byte();
      length |= (b & 0x7f) << shift;
      shift += 7;
      if ((b & 0x80) === 0 || shift > 35) break;
    }
    if (length < 0 || this.pos + length > this.bytes.length) {
      throw new Error("Invalid 7-bit string length in GH chunk");
    }
    const raw = this.bytesOut(length);
    return new TextDecoder("utf-8").decode(raw);
  }
  guid(): string {
    return formatGuidBytes(this.bytesOut(16));
  }
}

function readBinItemValue(reader: BinReader, type: number): string {
  switch (type) {
    case 1:
      return reader.byte() !== 0 ? "True" : "False";
    case 2:
      return String(reader.byte());
    case 3:
      return String(reader.i16());
    case 4:
      return String(reader.i32());
    case 5:
      return String(reader.i64());
    case 6:
      return String(reader.u16());
    case 7:
      return String(reader.u32());
    case 8:
      return String(reader.u64());
    case 9:
      return String(reader.f32());
    case 10:
      return String(reader.f64());
    case 11: {
      // .NET decimal: 96-bit mantissa + scale byte in flags.
      const lo = reader.u32();
      const mid = reader.u32();
      const hi = reader.u32();
      const flags = reader.u32();
      const scale = (flags >>> 16) & 0xff;
      const mantissa = BigInt(lo) | (BigInt(mid) << 32n) | (BigInt(hi) << 64n);
      const value = Number(mantissa) / 10 ** scale;
      return String(flags >>> 31 ? -value : value);
    }
    case 12:
      return reader.string7();
    case 13:
      return String(reader.i64());
    case 14:
      return reader.guid();
    case 15:
      return `${reader.i32()},${reader.i32()}`;
    case 16:
      return `${reader.f32()},${reader.f32()}`;
    case 17:
      return `${reader.i32()},${reader.i32()},${reader.i32()},${reader.i32()}`;
    case 18:
      return `${reader.f32()},${reader.f32()},${reader.f32()},${reader.f32()}`;
    case 19: {
      const b = reader.bytesOut(4);
      const hex = [...b].map((x) => x.toString(16).padStart(2, "0")).join("");
      return `#${hex.slice(2)}`;
    }
    case 20: {
      const len = reader.i32();
      if (len < 0) throw new Error("Invalid buffer length in GH chunk");
      reader.bytesOut(len);
      return `[buffer:${len}]`;
    }
    case 30:
    case 31:
      return `${reader.f64()},${reader.f64()},${reader.f64()}`;
    case 32: {
      const nums = Array.from({ length: 9 }, () => String(reader.f64()));
      return nums.join(",");
    }
    case 33:
      return `${reader.f64()},${reader.f64()},${reader.f64()},${reader.f64()}`;
    case 34:
      return `${reader.f64()} To ${reader.f64()}`;
    case 35:
      return `${reader.f32()} To ${reader.f32()}`;
    case 36:
      return Array.from({ length: 6 }, () => String(reader.f64())).join(",");
    default:
      throw new Error(`Unsupported GH chunk item type ${type}`);
  }
}

function parseBinChunks(reader: BinReader): BinChunk[] {
  const chunks: BinChunk[] = [];
  while (!reader.done) {
    const name = reader.string7();
    if (!name) continue;
    const index = reader.i32();
    const itemCount = reader.i32();
    const chunkCount = reader.i32();
    if (itemCount < 0 || itemCount > 100000 || chunkCount < 0 || chunkCount > 100000) {
      throw new Error(`Invalid GH chunk counts for '${name}'`);
    }
    const items: BinItem[] = [];
    for (let i = 0; i < itemCount; i++) {
      const itemName = reader.string7();
      const itemIndex = reader.i32();
      const itemType = reader.i32();
      const text = readBinItemValue(reader, itemType);
      items.push({ name: itemName, index: itemIndex, type: itemType, text });
    }
    const subChunks = parseBinChunksLimited(reader, chunkCount);
    chunks.push({ name, index, items, chunks: subChunks });
  }
  return chunks;
}

function parseBinChunksLimited(reader: BinReader, count: number): BinChunk[] {
  const chunks: BinChunk[] = [];
  for (let i = 0; i < count; i++) {
    const name = reader.string7();
    const index = reader.i32();
    const itemCount = reader.i32();
    const chunkCount = reader.i32();
    if (itemCount < 0 || itemCount > 100000 || chunkCount < 0 || chunkCount > 100000) {
      throw new Error(`Invalid GH chunk counts for '${name}'`);
    }
    const items: BinItem[] = [];
    for (let j = 0; j < itemCount; j++) {
      const itemName = reader.string7();
      const itemIndex = reader.i32();
      const itemType = reader.i32();
      items.push({ name: itemName, index: itemIndex, type: itemType, text: readBinItemValue(reader, itemType) });
    }
    const subChunks = parseBinChunksLimited(reader, chunkCount);
    chunks.push({ name, index, items, chunks: subChunks });
  }
  return chunks;
}

const BIN_OBJECT_PARENT_TAGS = new Set(["definitionobjects", "objects"]);

function binChunkToXNode(chunk: BinChunk, parentTagLower: string): XNode {
  const attrs: Record<string, string> = { index: String(chunk.index) };
  const hasIdentity = chunk.items.some((it) =>
    ["InstanceGuid", "ID_Guid"].includes(it.name),
  );
  if (
    BIN_OBJECT_PARENT_TAGS.has(parentTagLower) ||
    (hasIdentity &&
      !STRUCTURAL_TAGS.has(chunk.name.toLowerCase()) &&
      !/param/i.test(chunk.name))
  ) {
    attrs["data-gh-object"] = "1";
  }
  if (/param/i.test(chunk.name) || /parameter/i.test(chunk.name)) {
    attrs["data-gh-param"] = "1";
  }
  const node: XNode = { tag: chunk.name || "Chunk", attrs, children: [], text: "" };
  for (const item of chunk.items) {
    node.children.push({
      tag: "Item",
      attrs: { name: item.name, index: String(item.index), type: String(item.type) },
      children: [],
      text: item.text,
    });
  }
  for (const sub of chunk.chunks) {
    node.children.push(binChunkToXNode(sub, chunk.name.toLowerCase()));
  }
  return node;
}

/* ------------------------------------------------------------------ */
/* Public entry points                                                 */
/* ------------------------------------------------------------------ */

/** Parse a `.ghx` XML string into an OpenRhino blueprint graph. */
export function parseGhxString(xml: string, options?: GhImportOptions): GhImportResult {
  const trimmed = xml.replace(/^﻿/, "").trim();
  if (!trimmed) throw new Error("parseGhxString: empty Grasshopper XML");
  if (!trimmed.startsWith("<")) {
    throw new Error("parseGhxString: input does not look like GHX XML (expected '<')");
  }
  const root = parseXml(xml);
  return buildGraphFromRoot(root, options, "ghx-xml");
}

function looksLikeXml(bytes: Uint8Array): boolean {
  const sample = new TextDecoder("utf-8").decode(bytes.slice(0, Math.min(bytes.length, 512)));
  return sample.replace(/^﻿/, "").trimStart().startsWith("<");
}

/**
 * Parse `.gh` bytes: gunzips when needed, then handles either an XML
 * payload (some exporters) or the binary GH_Archive chunk tree.
 */
export async function parseGhBytes(
  bytes: Uint8Array,
  options?: GhImportOptions,
): Promise<GhImportResult> {
  if (!bytes || bytes.length === 0) throw new Error("parseGhBytes: empty .gh data");
  const gzipped = isGzip(bytes);
  const decompressed = gzipped ? await decompressGzip(bytes) : bytes;
  return buildGhImportResult(decompressed, options, gzipped ? "gh-gzip-xml" : "gh-binary");
}

/** Synchronous variant of {@link parseGhBytes} (pure-JS inflate). */
export function parseGhBytesSync(
  bytes: Uint8Array,
  options?: GhImportOptions,
): GhImportResult {
  if (!bytes || bytes.length === 0) throw new Error("parseGhBytes: empty .gh data");
  const gzipped = isGzip(bytes);
  const decompressed = gzipped ? decompressGzipSync(bytes) : bytes;
  return buildGhImportResult(decompressed, options, gzipped ? "gh-gzip-xml" : "gh-binary");
}

function buildGhImportResult(
  decompressed: Uint8Array,
  options: GhImportOptions | undefined,
  binaryFormat: GhImportFormat,
): GhImportResult {
  if (looksLikeXml(decompressed)) {
    const text = new TextDecoder("utf-8").decode(decompressed);
    const result = parseGhxString(text, options);
    return { ...result, format: binaryFormat === "gh-gzip-xml" ? "gh-gzip-xml" : "ghx-xml" };
  }
  // Binary GH_Archive chunk tree.
  const reader = new BinReader(decompressed);
  let chunks: BinChunk[];
  try {
    chunks = parseBinChunks(reader);
  } catch (err) {
    throw new Error(
      `parseGhBytes: could not parse binary GH_Archive (${err instanceof Error ? err.message : String(err)})`,
    );
  }
  const root: XNode = { tag: "#root", attrs: {}, children: [], text: "" };
  for (const chunk of chunks) root.children.push(binChunkToXNode(chunk, "#root"));
  const result = buildGraphFromRoot(root, options, "gh-binary");
  return result;
}

/** Convenience: pick the right parser from a file name. */
export async function parseGhFile(
  bytes: Uint8Array,
  fileName: string,
  options?: GhImportOptions,
): Promise<GhImportResult> {
  const opts: GhImportOptions = { ...options, sourceName: options?.sourceName ?? fileName };
  if (/\.ghx$/i.test(fileName)) {
    return parseGhxString(new TextDecoder("utf-8").decode(bytes), opts);
  }
  return parseGhBytes(bytes, opts);
}

export function detectGhFormat(bytes: Uint8Array): GhImportFormat {
  if (isGzip(bytes)) return "gh-gzip-xml";
  if (looksLikeXml(bytes)) return "ghx-xml";
  return "gh-binary";
}

export const parseGHXString = parseGhxString;
export const parseGh = parseGhBytes;
export const importGhBytes = parseGhBytes;
export const importGhxString = parseGhxString;
