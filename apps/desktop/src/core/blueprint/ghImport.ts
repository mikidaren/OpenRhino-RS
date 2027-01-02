import {DATA_PANEL_KIND,supportsDataPanelType} from "./dataPanelReport";
import { GH_DIVIDE_DOMAIN2_GUID, inspectStockDivideDomain2, stockDivideDomain2Pin, stockDivideDomain2WireKey, type StockDivideDomain2 } from "./ghStockDivideDomain2Archive";
import { GH_DIVIDE_CURVE_GUID, GH_REPEAT_DATA_GUID, GH_SHORTEST_LIST_GUID, GH_STOCK_VECTOR_GUID, inspectStockListArchive, stockListPin, stockVectorSourceReceipt, type StockListArchive } from "./ghStockListArchive";
import { GH_STOCK_BOOLEAN_GUID, STOCK_BOOLEAN_RELAY, inspectStockBoolean, readBooleanToggleArchive, stockBooleanWireState } from "./ghStockBooleanArchive";
import { GH_DISPATCH_GUID, inspectStockDispatch, stockDispatchPin, stockDispatchMask, stockDispatchPlainPort, stockDispatchStoredPoints, stockDispatchWireState } from "./ghStockDispatchArchive";
import { GH_CONSTRUCT_PLANE_GUID, inspectStockConstructPlane, constructPlanePin, constructPlaneWireState } from "./ghStockConstructPlaneArchive";
import { GH_AREA_GUID, inspectStockArea, stockAreaPin, stockAreaWireState } from "./ghStockAreaArchive";
import { GH_EXPRESSION_GUID, GH_EVALUATE_GUID, inspectStockExpression, stockExpressionPin, stockStaticFormula } from "./ghStockExpressionArchive";
import { GH_ROTATE3D_GUID, inspectStockRotate3D, rotate3dPin, rotate3dDegrees, rotate3dWireState, ROTATE3D_RADIANS_TO_DEGREES, ROTATE3D_INPUTS } from "./ghStockRotate3DArchive";
import { GH_DECONSTRUCT_POINT_GUID, inspectStockDeconstructPoint, deconstructPointPin, deconstructPointSourceState } from "./ghStockDeconstructPoint";
import { GH_STOCK_POINT_GUID, inspectStockPoint, stockPointNeedsArchive, stockPointParams, stockPointSourceState } from "./ghStockPointArchive";
import { GH_NEGATIVE_GUID, MISSING_NEGATIVE_INPUT, isNegativeScalar, negativeSourceState, stockNegativePin } from "./ghStockNegative";
import { GH_GRAPH_MAPPER_GUID } from "./ghStockGraphMapperArchive";
import { STOCK_ARC_ARCHIVE_MARKER, STOCK_ARC_MISSING_MARKER, stockArcMissingInputs } from "./ghStockArcArchive";
import { GH_PANEL_GUID } from "./ghStockPanelArchive";
import { GH_CIRCLE_PLANE_GUID } from "./ghStockCircle";
import { GH_CIRCLE_CNR_GUID, inspectStockCircleCnr, stockCircleCnrHasFixedXy, stockCircleCnrPin, type StockCircleCnrArchive } from "./ghStockCircleCnrArchive";
import { GH_ARC_GUID, RAD_TO_ARC_DEG, lowerStockArcs } from "./ghStockArc";
import { GH_REMAP_GUID, lowerStockScalarRemaps, REMAP_DOMAINS } from "./ghStockScalarRemap";
import { isStockStreamGuid } from "./ghStockStreamArchive";
import { GH_GRAFT_TREE, GH_PATH_MAPPER } from "./ghStockTreeArchive";
import { GH_LIST_ITEM_GUID, GH_LIST_ITEM_ORIGINAL, listItemPin, readListItemParameterData } from "./ghListItemArchive";
/*
 * Browser Grasshopper `.gh` / `.ghx` importer (Wave Q-23B) — pure TS.
 *
 * `.ghx` is the XML serialization of a GH_Archive; `.gh` is the same
 * archive as a binary chunk tree, in native Grasshopper files wrapped
 * in a raw DEFLATE stream (not gzip — verified against Rhino 9 native
 * tutorials; some exporters gzip instead). This module parses both
 * without any DOM dependency (own XML tokenizer, own DEFLATE/gzip
 * decoder with a `DecompressionStream` fast path), maps 40+ Grasshopper
 * components onto the TOMO3D 220-node catalog kinds, converts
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
  BlueprintTreeBranch,
  NodeInstance,
  NodeSpec,
  PinType,
  PinValue,
  Wire,
} from "../../types/blueprint";
import { buildCatalog, bv, fv, iv, sv, vecPin } from "./catalog";
import { resolveGhRelaySources } from "./ghRelayResolution";
import { blueprintBooleanToken } from "./literalDraft";
import {
  dagHierarchicalLayout,
  estimateNodeHeightForLayout,
} from "./blueprintReadability";

export const GH_UNMAPPED_KIND = "gh.unmapped";
export const GH_NODE_WIDTH = 248;
const GH_EVENT_KIND = "event.on_build";
const GH_VIEWPORT_KIND = "output.viewport";
const GH_CURVE_PREVIEW_KIND = "output.curve_preview";
const GH_LINE_PARAMETER_GUID = "8529dbdf-9b6f-42e9-8e1f-c7a2bde56a70";
const GH_RELAY_GUID = "b6236720-8d88-4289-93c3-ac4c99f9b97b";
const GH_SLIDER_GUID = "57da07bd-ecab-415d-9d86-af36d7073abc";
const GH_NUMBER_PARAM_GUID = "3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312";
const GH_TEXT_PARAM_GUID = "3ede854e-c753-40eb-84cb-b48008f14fd4";
const GH_TRIG_OUTPUT = new Map<string, "sin" | "cos">([
  ["7663efbb-d9b8-4c6a-a0da-c3750a7bbe77", "sin"],
  ["d2d2a900-780c-4d58-9a35-1f9d8d35df6f", "cos"],
]);
const GH_POWER_GUID = "78fed580-851b-46fe-af2f-6519a9d378e0";
const GH_POWER_INPUT_PINS = ["base", "exp"] as const;
const GH_RANGE_GUID = "9445ca40-cc73-4861-a455-146308676855";
const GH_SERIES_GUID = "e64c5fb1-845c-4ab1-8911-5f338516ba67";
const GH_REVERSE_LIST_GUID = "6ec97ea8-c559-47a2-8d0f-ce80c794d1f4";
const GH_WEAVE_GUID = "50faccbd-9c92-4175-a5fa-d65e36013db6";
const GH_MOVE_GUID = "e9eb1dcf-92f6-4d4d-84ae-96222d60f56b";
const GH_SURFACE_PARAM_GUID = "deaf8653-5528-4286-807c-3de8b8dad781";
const GH_CURVE_PARAM_GUID = "d5967b9f-e8ee-436b-a8ad-29fdcecf32d5";
const GH_CULL_PATTERN_GUID = "008e9a6f-478a-4813-8c8a-546273bc3a6b";
// Stock Grasshopper Count is a nonnegative signed Int32.
const GH_MAX_SERIES_COUNT = 2147483647;
const GH_CONSTRUCT_DOMAIN_GUID = "d1a28e95-cf96-4936-bf34-8bf142d731bf";
const GH_DECONSTRUCT_DOMAIN_GUID = "825ea536-aebb-41e9-af32-8baeb2ecb590";
const SCALAR_EXPRESSION = "math.expression_scalar";
const GH_UNIT_VECTOR_AXES = new Map<string, "x" | "y" | "z">([
  ["79f9fbb3-8f1d-4d9a-88a9-f7961b1012cd", "x"],
  ["d3d195ea-2d59-4ffa-90b1-8b7ff3369f69", "y"],
  ["9103c240-a6a9-4223-9b42-dbd19bf38e2b", "z"],
]);
const GH_SPHERE_GUID = "dabc854d-f50e-408a-b001-d043c7de151d";
const GH_ROTATE_GUID = "b7798b74-037e-4f0c-8ac7-dc1043d093e0";
const GH_SCALE_GUID = "4d2a06bd-4b0f-4c65-9ee0-4220e4c01703";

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
/* Grasshopper component -> TOMO3D kind mapping table               */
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
  Loft: "nurbs.loft",
  LoftCurveList: "list.loft_curve_list",
  // Transforms. Every entry below is only a *candidate*: chooseKind()
  // re-checks the component's serialized input ports against the catalog
  // pins (see gateTransformKind) and downgrades to gh.unmapped with a
  // named reason when they do not match exactly. Notably absent:
  //   Orient — GH Orient maps a geometry from a source plane to a target
  //     plane, while catalog transform.orient expects origin + tilt_deg +
  //     facing_deg; sharing the name does not make them the same node.
  //   Array — the Grasshopper 2-D array (Geometry, Vector X, Vector Y,
  //     Count X, Count Y) is not a linear array.
  Move: "transform.move",
  Rotate: "transform.rotate_axis",
  RotateAxis: "transform.rotate_axis",
  RotateZ: "transform.rotate_z",
  Scale: "transform.scale",
  ScaleNU: "transform.scale",
  Mirror: "transform.mirror",
  Twist: "transform.twist",
  Taper: "transform.taper",
  Bend: "transform.bend",
  Shear: "transform.shear",
  LinearArray: "transform.linear_array",
  PolarArray: "transform.polar_array",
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
  // Real GHX (GH_IO) serializes every parameter of a component as a
  // `<chunk name="Param" index="i">` inside the component's Container
  // chunk (inputs first, then outputs); our own exporter writes
  // param_input / param_output chunks instead. Accept both spellings.
  if (
    tag === "chunk" &&
    /^(?:(?:param|parameter)(?:_(?:input|output))?|(?:input|output)param)$/i.test((getAttrCI(node, ["name"]) ?? "").trim())
  ) {
    return true;
  }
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
  // Native binary: a ParameterData chunk is a transparent container
  // holding InputParam/OutputParam chunks (Format, Expression and other
  // variable-parameter components) — it is not itself a parameter.
  if (tag === "parameterdata") return false;
  // Binary chunks name parameter classes directly ("FloatParameter", ...).
  return /param/i.test(node.tag) && !OBJECT_TAGS.has(tag);
}

function isGroupElementTag(tag: string): boolean {
  return tag.toLowerCase() === "object" || OBJECT_TAGS.has(tag.toLowerCase());
}

/** Collect `<Item name=...>` texts under `node`, skipping nested objects/params. */
function collectItems(
  node: XNode,
  options: { skipParams: boolean; skipNestedObjects: boolean; skipPersistentData?: boolean },
): Map<string, string[]> {
  const map = new Map<string, string[]>();
  const walk = (el: XNode, isRoot: boolean) => {
    for (const child of el.children) {
      if (options.skipPersistentData && ghArchiveLabel(child) === "persistentdata") continue;
      const tag = child.tag.toLowerCase();
      if (!isRoot || child !== el) {
        if (options.skipNestedObjects && isGroupElementTag(child.tag)) continue;
        if (options.skipParams && isParamElement(child)) continue;
      }
      if (tag === "item") {
        const name = getAttrCI(child, ["name", "id", "key"]);
        if (name) {
          const arr = map.get(name) ?? [];
          // Keep nested rectangle coordinates separate: flattening X=-900,
          // Y=-80, Width=1600, Height=800 looks like a two-number point.
          const structuredBounds = ["bounds", "boundingbox", "rectangle", "position", "location"].includes(normKey(name))
            && child.children.some(c => c.tag.toLowerCase() === "x");
          arr.push(structuredBounds
            ? child.children.map(c => `${c.tag}=${textContent(c).trim()}`).join(",")
            : textContent(child).trim());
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
  bounds?: { x: number; y: number; width: number; height: number; explicitSize: boolean };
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
  if (nk === "inputs" || nk === "inputparam" || nk === "inputparams" || nk === "paraminput" || nk === "paraminputs") return "Input";
  if (nk === "outputs" || nk === "outputparam" || nk === "outputparams" || nk === "paramoutput" || nk === "paramoutputs") return "Output";
  if (/output/.test(tag)) return "Output";
  if (/input/.test(tag)) return "Input";
  return inherited;
}

function sourcesFromElement(node: XNode, items: Map<string, string[]>): string[] {
  const out: string[] = [];
  const indexed: Array<{ index: number; guid: string }> = [];
  const collectIndexed = (el: XNode) => {
    for (const child of el.children) {
      if (child.tag.toLowerCase() === "item" && normKey(getAttrCI(child, ["name"]) ?? "") === "source") {
        const raw = getAttrCI(child, ["index"]);
        const [guid] = parseGuidList(textContent(child));
        if (guid && raw !== undefined && /^\d+$/.test(raw)) indexed.push({ index: Number(raw), guid });
      } else if (!isParamElement(child)) {
        collectIndexed(child);
      }
    }
  };
  collectIndexed(node);
  indexed.sort((a, b) => a.index - b.index);
  for (const item of indexed) out.push(item.guid);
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
          (attrParamName && !/^(?:(?:param|parameter)(?:_(?:input|output))?|(?:input|output)param)$/i.test(attrParamName) ? attrParamName : undefined) ??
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
  if (params.length === 0) {
    // Native standalone parameter objects (Panel, Relay, Number, Point,
    // sliders, knobs, ...) have no param_input/param_output chunks: the
    // Container itself is the parameter. Its Source items are the
    // object's inputs and its InstanceGuid is its (implicit) output, so
    // synthesize those two params or every wire touching the object is
    // lost. Output is pushed first so GUID-owner registration prefers it.
    const items = collectItems(objectElement, { skipParams: true, skipNestedObjects: true });
    const lookup = itemLookup(items);
    const guid = cleanGuid(
      getNamedValue(lookup, ["InstanceGuid", "InstanceID", "Guid"]) ?? "",
    );
    if (guid) {
      const name = getNamedValue(lookup, ["Name"]) ?? "";
      const nickName = getNamedValue(lookup, ["NickName", "Nickname"]) ?? "";
      const sources = sourcesFromElement(objectElement, items);
      params.push({
        name,
        nickName,
        guid,
        typeName: "",
        direction: "Output",
        sources: [],
        items,
        element: objectElement,
      });
      if (sources.length > 0) {
        params.push({
          name,
          nickName,
          guid,
          typeName: "",
          direction: "Input",
          sources,
          items,
          element: objectElement,
        });
      }
    }
  }
  return params;
}

function ghBounds(x: number, y: number, width?: number, height?: number) {
  const explicitSize = width !== undefined && height !== undefined && width > 0 && height > 0 &&
    [x, y, width, height].every(Number.isFinite);
  return { x, y, width: width ?? GH_NODE_WIDTH, height: height ?? 180, explicitSize };
}

function parseBoundsText(text: string): GhObjectInfo["bounds"] {
  const labelled = (key: string): number | undefined => {
    const m = new RegExp(`${key}\\s*=\\s*([-+]?\\d+(?:\\.\\d+)?)`, "i").exec(text);
    return m ? Number.parseFloat(m[1]) : undefined;
  };
  const x = labelled("X");
  const y = labelled("Y");
  const w = labelled("Width");
  const h = labelled("Height");
  if (x !== undefined && y !== undefined) {
    return ghBounds(x, y, w, h);
  }
  const nums = parseNumbers(text);
  if (nums.length >= 4) return ghBounds(nums[0], nums[1], nums[2], nums[3]);
  if (nums.length === 2) return ghBounds(nums[0], nums[1]);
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
      // Real GHX writes rectangles/points as items with child elements,
      // e.g. <item name="Bounds"><X>100</X><Y>200</Y><Width>248</Width>...</item>
      if (tag === "item") {
        const itemName = normKey(getAttrCI(child, ["name", "id"]) ?? "");
        if (["bounds", "boundingbox", "pivot", "position", "rectangle", "location"].includes(itemName)) {
          const num = (el2: XNode, names: string[]): number | undefined => {
            const attr = parseFirstNumber(getAttrCI(el2, names));
            if (attr !== undefined) return attr;
            for (const c of el2.children) {
              if (names.some((n) => n.toLowerCase() === c.tag.toLowerCase())) {
                const v = parseFirstNumber(textContent(c).trim());
                if (v !== undefined) return v;
              }
            }
            return undefined;
          };
          const bx = num(child, ["x", "left"]);
          const by = num(child, ["y", "top"]);
          if (bx !== undefined && by !== undefined) {
            found = ghBounds(bx, by, num(child, ["width", "w"]), num(child, ["height", "h"]));
            return;
          }
        }
      }
      if (["bounds", "position", "location", "rectangle", "boundingbox"].includes(tag)) {
        const x = parseFirstNumber(getAttrCI(child, ["x", "X", "left"]));
        const y = parseFirstNumber(getAttrCI(child, ["y", "Y", "top"]));
        const w = parseFirstNumber(getAttrCI(child, ["width", "Width", "w"]));
        const h = parseFirstNumber(getAttrCI(child, ["height", "Height", "h"]));
        if (x !== undefined && y !== undefined) {
          found = ghBounds(x, y, w, h);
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
      // Native Object chunks name the component type GUID "GUID" and
      // the distinct instance GUID "InstanceGuid" inside Container.
      (instanceGuid ? getNamedValue(lookup, ["GUID"]) : undefined) ??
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

function stockSlider(obj: GhObjectInfo): XNode | undefined {
  if (obj.componentGuid.toLowerCase() !== GH_SLIDER_GUID) return;
  const container = ghArchiveEntries(obj.element).find(child => ghArchiveLabel(child) === "container");
  return container && ghArchiveEntries(container).find(child => ghArchiveLabel(child) === "slider");
}

function stockSliderField(fields: readonly XNode[], name: string): string | undefined {
  const field = fields.find(item =>
    item.tag.toLowerCase() === "item" && ghArchiveLabel(item) === name);
  return field && textContent(field).trim();
}

function sliderKindFor(obj: GhObjectInfo): string {
  // GH_IO names the serialized accuracy Interval, not SliderType.
  // Do not infer Odd/Even quantization from the stored value.
  const slider = stockSlider(obj);
  const accuracy = slider && stockSliderField(ghArchiveEntries(slider), "interval");
  if (accuracy === "1") return "input.int_slider";
  if (accuracy === "0") return "input.float_slider";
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

/** Resolves a wired GH param to a literal scalar/vector when its source is a baked parameter. */
export interface GhUpstreamLiteralResolver {
  scalarOf(param: GhParamInfo): number | undefined;
  vecOf(param: GhParamInfo): { x: number; y: number; z: number } | undefined;
}

type TransformGateResult = { kind: string } | { unsupported: string };

function isPositiveZDirection(v: { x: number; y: number; z: number }): boolean {
  const len = Math.hypot(v.x, v.y, v.z);
  if (!Number.isFinite(len) || len < 1e-12) return true; // no usable literal; treat as GH default axis
  return Math.abs(v.x / len) < 1e-4 && Math.abs(v.y / len) < 1e-4 && v.z / len > 0.9999;
}

/**
 * Exact port-semantics gate for Transform components. The name-based map
 * in GH_COMPONENT_MAP is only a candidate: a Grasshopper component is
 * mapped to a catalog kind here only when its serialized input ports are
 * compatible with that kind's pins (catalog.ts):
 *   transform.move        Geometry + Vector
 *   transform.rotate_axis Geometry + Plane|Axis + Angle, or Geometry + Angle
 *   transform.rotate_z    Geometry + Angle (+ optional Center), no Plane/Axis
 *   transform.scale       Geometry + Center/Point + uniform Factor, or a
 *                         Vector Factor for Scale NU
 *   transform.twist       Geometry + Angle + optional Start/End at the GH
 *                         defaults (0 and 1, the full-height range the
 *                         catalog node twists over)
 *   transform.mirror      Geometry + Plane
 *   transform.linear_array Geometry + Vector + Count
 *   transform.polar_array Geometry + Center + Axis + Angle + Count, where
 *                         the catalog node rotates about Z only, so Axis
 *                         must be (or resolve to) the +Z direction
 *   transform.bend        Geometry + Angle only (catalog bends in XY)
 *   transform.taper       Geometry + TopScale only (catalog tapers along Z)
 *   transform.shear       Geometry + ShearX/ShearY only
 * Anything else is reported unsupported by the caller instead of being
 * silently substituted with a look-alike node.
 */
function gateTransformKind(
  obj: GhObjectInfo,
  intendedKind: string,
  upstream?: GhUpstreamLiteralResolver,
): TransformGateResult {
  const inputs = obj.params.filter((p) => p.direction !== "Output");
  const hasParam = (...aliases: string[]): boolean => {
    const wanted = new Set(aliases.map(normKey));
    return inputs.some((p) => wanted.has(normKey(p.name)) || wanted.has(normKey(p.nickName)));
  };
  const findInputParam = (...aliases: string[]): GhParamInfo | undefined => {
    const wanted = new Set(aliases.map(normKey));
    return inputs.find((p) => wanted.has(normKey(p.name)) || wanted.has(normKey(p.nickName)));
  };
  const unsupported = (detail: string): TransformGateResult => ({ unsupported: detail });
  const label = readableGhLabel(obj);

  switch (intendedKind) {
    case "transform.move":
      if (hasParam("Plane", "Axis", "Angle", "Count", "Factor", "Center", "Point", "Start", "End", "VectorX", "VectorY")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.move (Geometry + Vector)`,
        );
      }
      return { kind: intendedKind };
    case "transform.rotate_axis": {
      // A wired Plane/Axis cannot be decomposed into literal origin+axis
      // here, so mapping would silently substitute the catalog default
      // axis instead of the user's wired input. Reject it outright.
      for (const spec of [
        { label: "Plane", names: ["Plane", "P"] },
        { label: "Axis", names: ["Axis", "Ax", "Line"] },
      ]) {
        const param = findInputParam(...spec.names);
        if (param && param.sources.length > 0) {
          const wiredName = param.name?.trim() || param.nickName?.trim() || spec.label;
          return unsupported(
            `Grasshopper ${label} ${spec.label} input (${wiredName}) is wired, but transform.rotate_axis cannot represent a wired ${spec.label}; mapping it would silently use the default axis/plane`,
          );
        }
      }
      if (hasParam("Count", "Step", "Factor", "Start", "End", "Vector", "T")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.rotate_axis (Geometry + Plane/Axis + Angle)`,
        );
      }
      return { kind: intendedKind };
    }
    case "transform.rotate_z":
      if (hasParam("Plane", "Axis")) {
        // Delegate to the rotate_axis gate so a wired Plane/Axis is
        // rejected (gh.unmapped) instead of silently defaulted, while an
        // unwired/baked Plane/Axis still maps to rotate_axis.
        return gateTransformKind(obj, "transform.rotate_axis", upstream);
      }
      if (hasParam("Count", "Step", "Factor", "Start", "End", "Vector", "T")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.rotate_z (Geometry + Angle + Center)`,
        );
      }
      return { kind: intendedKind };
    case "transform.scale":
      if (hasParam("Angle", "Plane", "Axis", "Count", "Vector", "T", "Step", "Start", "End")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.scale (Geometry + Center + Factor)`,
        );
      }
      return { kind: intendedKind };
    case "transform.twist": {
      if (hasParam("Plane", "Axis", "Count", "Vector", "Step", "Factor", "Center", "Point")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.twist (Geometry + Angle + Start + End)`,
        );
      }
      for (const spec of [
        { label: "Start", names: ["Start", "S"], fallback: 0 },
        { label: "End", names: ["End", "E"], fallback: 1 },
      ]) {
        const param = findInputParam(...spec.names);
        let value: number | undefined;
        if (param && param.sources.length > 0) {
          value = upstream?.scalarOf(param);
          if (value === undefined) {
            return unsupported(
              `Grasshopper ${label} ${spec.label} input is wired, but transform.twist has no ${spec.label} pin to represent it`,
            );
          }
        } else {
          value = param
            ? parseFirstNumber(paramScalarText(param))
            : parseFirstNumber(getNamedValue(obj.lookup, [spec.label]));
        }
        if (value !== undefined && Math.abs(value - spec.fallback) > 1e-9) {
          return unsupported(
            `Grasshopper ${label} ${spec.label}=${value} cannot be represented by transform.twist, which twists over the full 0..1 range`,
          );
        }
      }
      return { kind: intendedKind };
    }
    case "transform.mirror": {
      // A wired Plane/Axis cannot be decomposed into literal origin+normal
      // here, so mapping would silently substitute the catalog default
      // plane instead of the user's wired input. Reject it outright.
      for (const spec of [
        { label: "Plane", names: ["Plane", "P"] },
        { label: "Axis", names: ["Axis", "Ax", "Line"] },
      ]) {
        const param = findInputParam(...spec.names);
        if (param && param.sources.length > 0) {
          const wiredName = param.name?.trim() || param.nickName?.trim() || spec.label;
          return unsupported(
            `Grasshopper ${label} ${spec.label} input (${wiredName}) is wired, but transform.mirror cannot represent a wired ${spec.label}; mapping it would silently use the default axis/plane`,
          );
        }
      }
      if (hasParam("Angle", "Axis", "Count", "Factor", "Start", "End", "Vector", "Step")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.mirror (Geometry + Plane)`,
        );
      }
      return { kind: intendedKind };
    }
    case "transform.linear_array":
      if (hasParam("VectorX", "VectorY", "CountX", "CountY", "Plane", "Axis", "Angle", "Center", "Point", "Factor")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.linear_array (Geometry + Vector + Count); a 2-D X/Y array is not a linear array`,
        );
      }
      return { kind: intendedKind };
    case "transform.polar_array": {
      if (hasParam("Vector", "T", "Step", "Factor", "Plane", "VectorX", "VectorY")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.polar_array (Geometry + Center + Axis + Angle + Count)`,
        );
      }
      const axisParam = inputs.find((p) => normKey(p.name) === "axis");
      if (axisParam) {
        if (axisParam.sources.length > 0) {
          const resolved = upstream?.vecOf(axisParam);
          if (!resolved || !isPositiveZDirection(resolved)) {
            return unsupported(
              `Grasshopper ${label} Axis input is not the +Z axis that transform.polar_array rotates around`,
            );
          }
        } else {
          const literal = vecFromObj(obj, ["Axis"]);
          if (literal && !isPositiveZDirection(literal)) {
            return unsupported(
              `Grasshopper ${label} Axis (${literal.x},${literal.y},${literal.z}) is not the +Z axis that transform.polar_array rotates around`,
            );
          }
        }
      }
      return { kind: intendedKind };
    }
    case "transform.bend":
      if (hasParam("Plane", "Axis", "Vector", "Count", "Center", "Point", "Factor", "Start", "End", "Step")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.bend (Geometry + Angle in the XY plane)`,
        );
      }
      return { kind: intendedKind };
    case "transform.taper":
      if (hasParam("Plane", "PlaneA", "PlaneB", "Axis", "Angle", "Count", "Vector", "Step", "Start", "End")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.taper (Geometry + TopScale along Z); Grasshopper tapers between two planes`,
        );
      }
      return { kind: intendedKind };
    case "transform.shear": {
      if (hasParam("Plane", "Axis", "Angle", "Count", "Vector", "Factor", "Step", "Start", "End")) {
        return unsupported(
          `Grasshopper ${label} serialized ports do not match transform.shear (Geometry + ShearX + ShearY)`,
        );
      }
      if (!hasParam("ShearX", "ShearY", "XShear", "YShear")) {
        return unsupported(
          `Grasshopper ${label} has no ShearX/ShearY ports for transform.shear (its Amount/Plane form cannot be represented exactly)`,
        );
      }
      return { kind: intendedKind };
    }
    default:
      return { kind: intendedKind };
  }
}

function chooseKind(
  obj: GhObjectInfo,
  upstream?: GhUpstreamLiteralResolver,
): { kind: string; mapped: boolean; reason?: string } {
  const component = obj.componentGuid.toLowerCase();
  if (component === GH_STOCK_BOOLEAN_GUID) return {kind:GH_UNMAPPED_KIND,mapped:false};
  if (component === GH_STOCK_VECTOR_GUID) return { kind: GH_UNMAPPED_KIND, mapped: false,
    reason: "The original Vector tree and wires are preserved; Grasshopper's Vector conversions are not evaluated natively" };
  if (component === GH_DIVIDE_DOMAIN2_GUID) return { kind: GH_UNMAPPED_KIND, mapped: false,
    reason: "The original Domain, U Count and V Count are preserved without evaluating Grasshopper surface subdivision as numeric division" };
  if (GH_UNIT_VECTOR_AXES.has(component)) return { kind: "math.make_vec3", mapped: true };
  if (GH_TRIG_OUTPUT.has(component)) {
    const value = findParamByNames(obj, ["Value", "x"]);
    const persistent = value && ghPersistentData(value.element);
    if (persistent && ghDataHasMultipleValues(persistent))
      return { kind: GH_UNMAPPED_KIND, mapped: false, reason: "The authored angle list needs a list-valued trigonometry node" };
    return { kind: "math.sin_cos", mapped: true };
  }
  if (component === GH_RANGE_GUID) return { kind: "list.range", mapped: true };
  if (component === GH_SERIES_GUID) return { kind: "list.series", mapped: true };
  if (component === GH_REVERSE_LIST_GUID) return { kind: "list.reverse_float", mapped: true };
  if (component === GH_DIVIDE_CURVE_GUID) return { kind: "list.curve_divide", mapped: true };
  if (component === GH_CULL_PATTERN_GUID) return { kind: "list.cull_bool_points", mapped: true };
  if (component === GH_ARC_GUID) return { kind: "curve.arc_plane", mapped: true };
  if (component === GH_CIRCLE_PLANE_GUID) return { kind: "curve.circle_plane", mapped: true };
  if (component === GH_CONSTRUCT_DOMAIN_GUID) return { kind: "math.construct_domain", mapped: true };
  if (component === GH_DECONSTRUCT_DOMAIN_GUID) return { kind: "math.deconstruct_domain", mapped: true };
  if (component === GH_PANEL_GUID || component === GH_GRAPH_MAPPER_GUID)
    return { kind: GH_UNMAPPED_KIND, mapped: false };
  if (component === GH_NUMBER_PARAM_GUID) return {
    kind: GH_UNMAPPED_KIND,
    mapped: false,
    reason: "The original Number values and wires were kept. Native Number parameter evaluation is not yet supported for this data or its connected inputs",
  };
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
    // Unsupported parameter identity outranks a display nickname such as
    // "Box". Keep the original node instead of synthesizing a primitive.
    if (/^(?:gh)?(?:param)?(?:mesh|brep|surface|geometry)$/.test(nk)) {
      return {
        kind: GH_UNMAPPED_KIND, mapped: false,
        reason: "No geometry imported. External Rhino object IDs cannot be resolved here; reconnect a supported source.",
      };
    }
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
      if (mapped === "curve.line" &&
          (obj.componentGuid.toLowerCase() === GH_LINE_PARAMETER_GUID || obj.items.has("Line")) &&
          (!internalizedLine(obj) || obj.params.some(p => p.direction !== "Output" && p.sources.length))) {
        return {
          kind: GH_UNMAPPED_KIND, mapped: false,
          reason: "This Line parameter does not contain one internalized line. Live, external, and multi-line parameters remain connected but are not evaluated as a sample line.",
        };
      }
      // Plane-based variants when a Plane input feeds the component.
      if (mapped === "curve.circle" && hasPlaneParam(obj)) return { kind: "curve.circle_plane", mapped: true };
      if (mapped === "curve.rectangle" && hasPlaneParam(obj)) return { kind: "curve.rectangle_plane", mapped: true };
      if (mapped === "curve.arc" && hasPlaneParam(obj)) return { kind: "curve.arc_plane", mapped: true };
      if (mapped.startsWith("transform.")) {
        const gate = gateTransformKind(obj, mapped, upstream);
        if ("unsupported" in gate) {
          return { kind: GH_UNMAPPED_KIND, mapped: false, reason: gate.unsupported };
        }
        return { kind: gate.kind, mapped: true };
      }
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
  center: ["Center", "Centre", "PlaneOrigin", "Origin", "Point"],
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
  total_angle_deg: ["TotalAngleDeg", "Angle", "Radians", "TotalAngle"],
  top_scale: ["TopScale", "Scale", "Factor"],
  shear_x: ["ShearX", "XShear"],
  shear_y: ["ShearY", "YShear"],
};

function paramScalarText(param: GhParamInfo): string | undefined {
  const lookup = itemLookup(param.items);
  const direct = getNamedValue(lookup, ["Value", "StaticValue", "Default", "Amount", "Current", "State"]);
  if (direct !== undefined) return direct;
  // Native binary PersistentData datum: Branch > Item > leaf item
  // (number / boolean / Coordinate / Interval / plane / Size). Only
  // leaf items qualify, so structured GHX datum elements (child
  // elements) are never flattened into a bogus scalar here.
  const DATUM_NAMES = new Set(["number", "boolean", "coordinate", "interval", "plane", "size", "value"]);
  let found: string | undefined;
  const walk = (el: XNode, insidePersistentData: boolean) => {
    for (const child of el.children) {
      if (found !== undefined) return;
      const chunkName =
        child.tag.toLowerCase() === "chunk" ? (getAttrCI(child, ["name"]) ?? "") : child.tag;
      const inPersistentData =
        insidePersistentData || normKey(chunkName) === "persistentdata";
      if (
        inPersistentData &&
        child.tag.toLowerCase() === "item" &&
        child.children.length === 0 &&
        DATUM_NAMES.has(normKey(getAttrCI(child, ["name", "id", "key"]) ?? ""))
      ) {
        const text = textContent(child).trim();
        if (
          text &&
          !text.startsWith("[buffer:") &&
          (/^(true|false)$/i.test(text) || parseNumbers(text).length > 0)
        ) {
          found = text;
          return;
        }
      }
      walk(child, inPersistentData);
    }
  };
  walk(param.element, false);
  return found;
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

// Real GH_IO XML writes Point3d / Vector3d / Plane values as items with
// nested child elements, e.g.
//   <item name="Value"><X>1</X><Y>2</Y><Z>3</Z></item>
//   <item name="Plane"><Origin><X>..</X>..</Origin><ZAxis><X>..</X>..</ZAxis></item>
// Flattening those to text ("123") loses the structure, so the GHX
// readers below look at the element tree directly.
function vecFromChildElements(el: XNode): { x: number; y: number; z: number } | undefined {
  const axisValue = (names: readonly string[]): number | undefined => {
    const attr = parseFirstNumber(getAttrCI(el, [...names]));
    if (attr !== undefined) return attr;
    for (const child of el.children) {
      if (names.some((n) => n.toLowerCase() === child.tag.toLowerCase())) {
        const v = parseFirstNumber(textContent(child).trim());
        if (v !== undefined) return v;
      }
    }
    return undefined;
  };
  const x = axisValue(["x"]);
  const y = axisValue(["y"]);
  const z = axisValue(["z"]);
  return x !== undefined && y !== undefined && z !== undefined ? { x, y, z } : undefined;
}

function findDescendantElement(
  root: XNode,
  tagNames: readonly string[],
  options: { skipParams?: boolean; skipNestedObjects?: boolean } = {},
): XNode | undefined {
  const wanted = new Set(tagNames.map((t) => t.toLowerCase()));
  let found: XNode | undefined;
  const walk = (el: XNode) => {
    for (const child of el.children) {
      if (found) return;
      if (options.skipParams && isParamElement(child)) continue;
      if (
        options.skipNestedObjects &&
        (isGroupElementTag(child.tag) ||
          (child.tag.toLowerCase() === "chunk" &&
            normKey(getAttrCI(child, ["name"]) ?? "") === "object"))
      ) {
        continue;
      }
      if (wanted.has(child.tag.toLowerCase())) {
        found = child;
        return;
      }
      walk(child);
      if (found) return;
    }
  };
  walk(root);
  return found;
}

function findItemElement(
  root: XNode,
  itemNames: readonly string[],
  options: { skipParams?: boolean; skipNestedObjects?: boolean } = {},
): XNode | undefined {
  const wanted = new Set(itemNames.map(normKey));
  let found: XNode | undefined;
  const walk = (el: XNode) => {
    for (const child of el.children) {
      if (found) return;
      if (options.skipParams && isParamElement(child)) continue;
      if (
        options.skipNestedObjects &&
        (isGroupElementTag(child.tag) ||
          (child.tag.toLowerCase() === "chunk" &&
            normKey(getAttrCI(child, ["name"]) ?? "") === "object"))
      ) {
        continue;
      }
      if (child.tag.toLowerCase() === "item") {
        const name = getAttrCI(child, ["name", "id", "key"]);
        if (name && wanted.has(normKey(name))) {
          found = child;
          return;
        }
      }
      walk(child);
      if (found) return;
    }
  };
  walk(root);
  return found;
}

/** GH_IO stores a Line as one pair of double-precision points. */
function internalizedLine(obj: GhObjectInfo): readonly [PinValue, PinValue] | undefined {
  const values = obj.items.get("Line");
  if (values?.length !== 1) return undefined;
  const item = findItemElement(obj.element, ["Line"], { skipParams: true, skipNestedObjects: true });
  if (item?.children.length) {
    const a = findDescendantElement(item, ["a", "start", "from"]);
    const b = findDescendantElement(item, ["b", "end", "to"]);
    const start = a && vecFromChildElements(a), end = b && vecFromChildElements(b);
    if (start && end) return [vecPin(start.x, start.y, start.z), vecPin(end.x, end.y, end.z)];
    const fields = ["ax", "ay", "az", "bx", "by", "bz"].map(key => {
      const child = findDescendantElement(item, [key]);
      return child ? parseFirstNumber(textContent(child)) : undefined;
    });
    const [ax, ay, az, bx, by, bz] = fields;
    if (ax !== undefined && ay !== undefined && az !== undefined &&
        bx !== undefined && by !== undefined && bz !== undefined) {
      return [vecPin(ax, ay, az), vecPin(bx, by, bz)];
    }
    return undefined;
  }
  const coords = parseNumbers(values[0]);
  return coords.length === 6
    ? [vecPin(coords[0], coords[1], coords[2]), vecPin(coords[3], coords[4], coords[5])]
    : undefined;
}

function vecFromItemElement(itemEl: XNode | undefined): { x: number; y: number; z: number } | undefined {
  if (!itemEl) return undefined;
  return vecFromChildElements(itemEl) ?? vecFromText(textContent(itemEl).trim());
}

function vecFromDescendantTags(
  root: XNode,
  tagNames: readonly string[],
): { x: number; y: number; z: number } | undefined {
  const el = findDescendantElement(root, tagNames);
  return el ? vecFromChildElements(el) : undefined;
}

function findParamByNames(obj: GhObjectInfo, aliases: readonly string[]): GhParamInfo | undefined {
  const wanted = new Set(aliases.map(normKey));
  return obj.params.find(
    (p) => wanted.has(normKey(p.name)) || wanted.has(normKey(p.nickName)),
  );
}

function vecFromObj(
  obj: GhObjectInfo,
  aliases: readonly string[],
): { x: number; y: number; z: number } | undefined {
  for (const alias of aliases) {
    const direct = vecFromText(getItemOrParam(obj, [alias]));
    if (direct) return direct;
  }
  // Nested GH_IO item elements at object level, e.g. <Item name="Vector"><X/>..</Item>.
  for (const alias of aliases) {
    const v = vecFromItemElement(
      findItemElement(obj.element, [alias], { skipParams: true, skipNestedObjects: true }),
    );
    if (v) return v;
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
  const POINTISH_ALIASES = new Set([
    "point", "vector", "coordinate", "origin", "center", "centre",
    "position", "vec", "location", "pt",
  ]);
  const wantsPoint = aliases.some((a) => POINTISH_ALIASES.has(normKey(a)));
  // Param-level X/Y/Z under a matching param name.
  const wanted = new Set(aliases.map(normKey));
  for (const param of obj.params) {
    if (!wanted.has(normKey(param.name)) && !wanted.has(normKey(param.nickName))) continue;
    const lookup = itemLookup(param.items);
    const px = parseFirstNumber(lookup.get("x"));
    const py = parseFirstNumber(lookup.get("y"));
    const pz = parseFirstNumber(lookup.get("z"));
    if (px !== undefined && py !== undefined && pz !== undefined) return { x: px, y: py, z: pz };
    // Nested GH_IO values inside the matching param, e.g. a baked Vector
    // <Item name="Value"><X/>..</Item>, or a Plane's <Origin>/<ZAxis>.
    const fromItem = vecFromItemElement(
      findItemElement(param.element, [...aliases, "Value"]),
    );
    if (fromItem) return fromItem;
    const fromOrigin = vecFromDescendantTags(param.element, ["origin", "planeorigin"]);
    if (fromOrigin) return fromOrigin;
    // Native baked Point datum: PersistentData Item named "Coordinate".
    if (wantsPoint) {
      const coord = vecFromText(lookup.get("coordinate"));
      if (coord) return coord;
    }
  }
  // Native Point parameter objects carry their datum as a Container-level
  // PersistentData "Coordinate" item (3xf64 flat text in binary chunks).
  if (wantsPoint) {
    const coord = vecFromText(getItemOrParam(obj, ["Coordinate"]));
    if (coord) return coord;
  }
  return undefined;
}

function planeOriginOf(obj: GhObjectInfo): { x: number; y: number; z: number } | undefined {
  return vecFromObj(obj, ["Plane", "PlaneOrigin"]);
}

type Vec3Like = { x: number; y: number; z: number };

/**
 * Decompose a Grasshopper Plane input (as serialized on the component)
 * into origin + normal. Catalog transform.rotate_axis / transform.mirror
 * take origin/axis Vec3 pins rather than a Plane pin, so this is the
 * exact bridge: axis = plane normal, origin = plane origin. Returns
 * undefined parts when no literal plane data is present (e.g. the Plane
 * input is wired) — callers must not invent a plane in that case.
 */
function planePartsFromObj(obj: GhObjectInfo): { origin?: Vec3Like; normal?: Vec3Like } {
  let origin = planeOriginOf(obj) ?? vecFromObj(obj, ["Origin"]);
  let normal = vecFromObj(obj, ["PlaneNormal", "Normal", "ZAxis", "PlaneZAxis"]);
  const planeParam =
    findParamByNames(obj, ["Plane", "P"]) ??
    obj.params.find((p) => normKey(lastTypeSegment(p.typeName)).includes("plane"));
  const scanElement = (el: XNode | undefined) => {
    if (!el) return;
    origin ??= vecFromDescendantTags(el, ["origin", "planeorigin"]);
    normal ??= vecFromDescendantTags(el, ["zaxis", "normal", "planezaxis", "axisz"]);
    const planeItem = findItemElement(el, ["Plane"]);
    if (planeItem) {
      origin ??= vecFromDescendantTags(planeItem, ["origin", "planeorigin"]);
      normal ??= vecFromDescendantTags(planeItem, ["zaxis", "normal", "planezaxis", "axisz"]);
      // Native binary Plane datum: flat leaf text of 9 doubles
      // (origin, X axis, Y axis); normal = X x Y.
      if (planeItem.children.length === 0) {
        const nums = parseNumbers(textContent(planeItem).trim());
        if (nums.length === 9) {
          origin ??= { x: nums[0], y: nums[1], z: nums[2] };
          if (!normal) {
            const xa = { x: nums[3], y: nums[4], z: nums[5] };
            const ya = { x: nums[6], y: nums[7], z: nums[8] };
            const cross = {
              x: xa.y * ya.z - xa.z * ya.y,
              y: xa.z * ya.x - xa.x * ya.z,
              z: xa.x * ya.y - xa.y * ya.x,
            };
            const len = Math.hypot(cross.x, cross.y, cross.z);
            if (len > 1e-12) {
              normal = { x: cross.x / len, y: cross.y / len, z: cross.z / len };
            }
          }
        }
      }
    }
  };
  if (planeParam) {
    const lookup = itemLookup(planeParam.items);
    origin ??=
      vecFromText(getNamedValue(lookup, ["Origin", "PlaneOrigin", "Location"])) ??
      vecFromText(getNamedValue(lookup, ["Value"]));
    normal ??= vecFromText(
      getNamedValue(lookup, ["Normal", "PlaneNormal", "ZAxis", "PlaneZAxis"]),
    );
    scanElement(planeParam.element);
  }
  scanElement(obj.element);
  return { origin, normal };
}

/** Decompose a GH Axis/Line input into start point + direction, if literal. */
function linePartsFromObj(obj: GhObjectInfo): { start?: Vec3Like; direction?: Vec3Like } {
  const axisParam = findParamByNames(obj, ["Axis", "Line"]);
  if (axisParam) {
    const lookup = itemLookup(axisParam.items);
    let start =
      vecFromText(getNamedValue(lookup, ["Start", "From", "Point0", "A", "Origin"])) ??
      vecFromDescendantTags(axisParam.element, ["from", "start", "pointatstart", "origin"]);
    let end =
      vecFromText(getNamedValue(lookup, ["End", "To", "Point1", "B"])) ??
      vecFromDescendantTags(axisParam.element, ["to", "end", "pointatend"]);
    const direct = vecFromText(paramScalarText(axisParam));
    if (!start) {
      const itemEl = findItemElement(axisParam.element, ["Axis", "Line", "Value"]);
      if (itemEl) {
        start ??= vecFromDescendantTags(itemEl, ["from", "start", "pointatstart", "origin"]);
        end ??= vecFromDescendantTags(itemEl, ["to", "end", "pointatend"]);
      }
    }
    if (start && end) {
      return { start, direction: { x: end.x - start.x, y: end.y - start.y, z: end.z - start.z } };
    }
    void direct;
    if (start) return { start };
  }
  return {};
}

const RAD_TO_DEG = 180 / Math.PI;

function stockRotateUsesDegrees(obj: GhObjectInfo): boolean {
  const angle = findParamByNames(obj, ["Angle", "A"]);
  return !!angle && parseBoolText(itemLookup(angle.items).get("usedegrees")) === true;
}

function nativeStockTrigInput(param: GhParamInfo | undefined, index?: number): boolean {
  if (!param) return index === undefined || index === 0;
  return param.direction !== "Output" && [normKey(param.name), normKey(param.nickName)]
    .some(key => key === "value" || key === "x") && (ghIndexedParam(param) ?? index ?? 0) === 0;
}

function stockTrigUsesDegrees(obj: GhObjectInfo): boolean {
  const value = findParamByNames(obj, ["Value", "x"]);
  return !!value && parseBoolText(itemLookup(value.items).get("usedegrees")) === true;
}

function isStockScaleFactor(component: string | undefined, kind: string | undefined, pin: string): boolean {
  return component === GH_SCALE_GUID && kind === "transform.scale" && pin === "factor";
}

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
  const params: Record<string, PinValue> = isInt
    ? { value: iv(Math.round(value)), min: iv(Math.round(min)), max: iv(Math.round(max)) }
    : { value: fv(value), min: fv(min), max: fv(max) };
  // Preserve archive fields independently of live slider semantics. Odd/Even
  // aren't enforced by the local Float editor, and the saved value may
  // disagree with the recorded parity. Neither one overrides the other.
  const slider = stockSlider(obj);
  if (slider) {
    const fields = ghArchiveEntries(slider);
    const raw = ["interval", "digits", "min", "max", "value"].map(name => stockSliderField(fields, name) ?? "");
    // Default stock records already round-trip through the three live parameters.
    // Only archive settings that would otherwise be lost.
    if (raw.every(v => v !== "" && Number.isFinite(Number(v))) &&
        /^[0-3]$/.test(raw[0]) && /^-?\d+$/.test(raw[1]) &&
        (Number(raw[0]) !== (isInt ? 1 : 0) || Number(raw[1]) !== 3)) {
      params.gh_slider_original = sv(JSON.stringify(raw));
    }
  }
  return params;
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

  // Kind-specific corrections (GH semantics -> TOMO3D pins).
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
    case "curve.line": {
      // An internalized GH Line parameter stores the two authored points in
      // one GH_IO Line item, not in the Start/End sockets of a Line component.
      const line = internalizedLine(obj);
      if (line) [params.start, params.end] = line;
      break;
    }
    case "solid.box":
    case "solid.chamfer_box":
      setVec("center", planeOrigin);
      break;
    case "solid.cylinder":
    case "solid.cone":
      setVec("base", planeOrigin);
      break;
    case "solid.sphere": {
      if (obj.componentGuid.toLowerCase() === GH_SPHERE_GUID) {
        const base = findParamByNames(obj, ["Base", "B"]);
        if (!base?.sources.length) setVec("center", vecFromObj(obj, ["Base", "B"]) ?? planeOrigin);
      } else {
        setVec("center", planeOrigin);
      }
      break;
    }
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
      setVec("offset", vecFromObj(obj, ["Vector", "T", "Offset", "Displacement", "Translation"]));
      break;
    case "transform.rotate_axis": {
      // GH Rotate rotates about its Plane: origin = plane origin,
      // axis = plane normal. GH Rotate Axis rotates about a Line:
      // origin = line start, axis = line direction. Stock Rotate's angle
      // parameter can store degrees instead of the default radians.
      const angle = parseFirstNumber(angleText());
      if (obj.componentGuid.toLowerCase() === GH_ROTATE_GUID) {
        if (angle !== undefined) setNum("angle_deg", angle * (stockRotateUsesDegrees(obj) ? 1 : RAD_TO_DEG));
      } else {
        setNum("angle_deg", (angle ?? 0) * RAD_TO_DEG || undefined);
      }
      const plane = planePartsFromObj(obj);
      const line = linePartsFromObj(obj);
      setVec(
        "origin",
        plane.origin ??
          line.start ??
          vecFromObj(obj, ["AxisStart", "Start", "Origin", "Center", "Point"]) ??
          planeOrigin,
      );
      setVec(
        "axis",
        plane.normal ??
          line.direction ??
          vecFromObj(obj, ["Axis", "Direction", "AxisVector"]) ??
          { x: 0, y: 0, z: 1 },
      );
      break;
    }
    case "transform.rotate_z":
      setNum("angle_deg", (parseFirstNumber(angleText()) ?? 0) * RAD_TO_DEG || undefined);
      setVec("center", vecFromObj(obj, ["Center", "Point", "C", "Origin"]) ?? planeOrigin);
      break;
    case "transform.twist":
    case "transform.bend":
      setNum("angle_deg", (parseFirstNumber(angleText()) ?? 0) * RAD_TO_DEG || undefined);
      break;
    case "math.sin_cos": {
      const trig = GH_TRIG_OUTPUT.get(obj.componentGuid.toLowerCase());
      if (!trig) {
        setNum("angle_deg", (parseFirstNumber(angleText()) ?? 0) * RAD_TO_DEG || undefined);
        break;
      }
      const degrees = stockTrigUsesDegrees(obj);
      const value = ghSingleNumber(getItemOrParam(obj, ["Value", "x"]));
      params.gh_trig_output = sv(trig);
      params.gh_trig_degrees = bv(degrees);
      if (value !== undefined) {
        params.gh_trig_original_angle = fv(value);
        setNum("angle_deg", value * (degrees ? 1 : RAD_TO_DEG));
      }
      break;
    }
    case "transform.polar_array": {
      if (angleText() !== undefined) {
        setNum("total_angle_deg", (parseFirstNumber(angleText()) ?? 0) * RAD_TO_DEG);
      }
      setVec("center", vecFromObj(obj, ["Center", "Point", "C", "Origin"]) ?? planeOrigin);
      const count = parseFirstNumber(getItemOrParam(obj, ["Count", "N"]));
      if (count !== undefined) params["count"] = iv(Math.round(count));
      break;
    }
    case "transform.scale": {
      // GH Scale has a uniform numeric Factor; GH Scale NU has a Vector
      // factor. Both land on the catalog Vec3 factor pin exactly.
      const factorVec = vecFromObj(obj, ["Factor", "Scale"]);
      if (factorVec) {
        params["factor"] = vecPin(factorVec.x, factorVec.y, factorVec.z);
      } else {
        const factor = parseFirstNumber(getItemOrParam(obj, ["Factor", "Scale"]));
        if (factor !== undefined) params["factor"] = vecPin(factor, factor, factor);
      }
      setVec("center", vecFromObj(obj, ["Center", "Point", "C", "Origin"]) ?? planeOrigin);
      break;
    }
    case "transform.mirror": {
      const plane = planePartsFromObj(obj);
      setVec("origin", plane.origin ?? planeOrigin ?? { x: 0, y: 0, z: 0 });
      setVec("normal", plane.normal ?? { x: 0, y: 0, z: 1 });
      break;
    }
    case "transform.linear_array": {
      setVec("step", vecFromObj(obj, ["Vector", "Step", "Offset", "Displacement"]));
      const count = parseFirstNumber(getItemOrParam(obj, ["Count", "N"]));
      if (count !== undefined) params["count"] = iv(Math.round(count));
      break;
    }
    case "transform.taper":
      setNum(
        "top_scale",
        parseFirstNumber(getItemOrParam(obj, ["TopScale", "TopScaleFactor", "Scale", "Factor"])),
      );
      break;
    case "transform.shear":
      setNum("shear_x", parseFirstNumber(getItemOrParam(obj, ["ShearX", "XShear"])));
      setNum("shear_y", parseFirstNumber(getItemOrParam(obj, ["ShearY", "YShear"])));
      break;
    case "input.vec3": {
      // GH Point parameter: baked PersistentData Coordinate(s). A
      // multi-point list cannot be one Vec3; keep the first real point
      // rather than the catalog default (0,0,0).
      const v = vecFromObj(obj, ["Coordinate", "Value", "Point", "Vector"]);
      if (v) {
        params["x"] = fv(v.x);
        params["y"] = fv(v.y);
        params["z"] = fv(v.z);
      }
      break;
    }
    case "input.plane": {
      const plane = planePartsFromObj(obj);
      if (plane.origin) params["origin"] = vecPin(plane.origin.x, plane.origin.y, plane.origin.z);
      if (plane.normal) params["normal"] = vecPin(plane.normal.x, plane.normal.y, plane.normal.z);
      break;
    }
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

function buildUnmappedParams(obj: GhObjectInfo, opaque = false): Record<string, PinValue> {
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
  // Stored branch leaves are not editable parameters. Skip other nested
  // persistence here as well, so it cannot replace the owned Text summary.
  const items = opaque
    ? collectItems(obj.element, { skipParams: true, skipNestedObjects: true, skipPersistentData: true })
    : obj.items;
  for (const [key, values] of items) {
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
  // Grasshopper accepts a Point/Vector (our Vec3) where a Plane (its
  // origin) or generic Geometry (a point) is required — native tutorial
  // wires rely on both conversions.
  if (a === "Vec3" && (b === "Plane" || b === "Geometry")) return true;
  if (b === "Vec3" && (a === "Plane" || a === "Geometry")) return true;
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

/**
 * Match a GH parameter to a catalog pin by the parameter's Name/NickName,
 * falling back to the pin's known GH aliases (PIN_ALIASES — e.g. GH
 * "Vector" feeds catalog "offset"/"step", GH "Angle" feeds "angle_deg").
 * This is name-based only; callers must not fall back to pin position for
 * transform components, whose GH port order differs from catalog order.
 */
function matchPinByParam<T extends { id: string; name: string }>(
  pins: readonly T[],
  param: GhParamInfo,
): T | undefined {
  const wanted = [normKey(param.name), normKey(param.nickName)].filter(Boolean);
  if (wanted.length === 0) return undefined;
  return pins.find((pin) => {
    const pinNames = new Set([
      normKey(pin.id),
      normKey(pin.name),
      ...(PIN_ALIASES[pin.id] ?? []).map(normKey),
    ]);
    return wanted.some((w) => pinNames.has(w));
  });
}

/**
 * GH input-port name -> catalog pin id for transform kinds whose GH port
 * order/names differ from the catalog's. A null entry means the GH port
 * has no catalog pin at all (e.g. Rotate's Plane, PolarArray's Axis,
 * Twist's Start/End): the wire is then dropped with a warning instead of
 * being misrouted to whichever pin happens to share its index.
 */
const TRANSFORM_TARGET_PINS: Readonly<Record<string, Readonly<Record<string, string | null>>>> = {
  "transform.move": {
    geometry: "geometry", g: "geometry", vector: "offset", t: "offset",
    offset: "offset", translation: "offset", displacement: "offset",
  },
  "transform.rotate_axis": {
    geometry: "geometry", g: "geometry", angle: "angle_deg", a: "angle_deg",
    axis: "axis", plane: null, p: null, origin: "origin", center: "origin", point: "origin",
  },
  "transform.rotate_z": {
    geometry: "geometry", g: "geometry", angle: "angle_deg", a: "angle_deg",
    center: "center", point: "center", c: "center", plane: null, p: null, axis: null,
  },
  "transform.scale": {
    geometry: "geometry", g: "geometry", center: "center", point: "center",
    c: "center", origin: "center", factor: "factor", scale: "factor", f: "factor",
  },
  "transform.twist": {
    geometry: "geometry", g: "geometry", angle: "angle_deg", a: "angle_deg",
    start: null, end: null, s: null, e: null,
  },
  "transform.mirror": {
    geometry: "geometry", g: "geometry", plane: null, p: null,
    origin: "origin", normal: "normal",
  },
  "transform.linear_array": {
    geometry: "geometry", g: "geometry", vector: "step", t: "step", step: "step", count: "count", n: "count",
  },
  "transform.polar_array": {
    geometry: "geometry", g: "geometry", center: "center", point: "center", c: "center",
    axis: null, angle: "total_angle_deg", a: "total_angle_deg", count: "count", n: "count",
  },
  "transform.bend": { geometry: "geometry", g: "geometry", angle: "angle_deg", a: "angle_deg" },
  "transform.taper": {
    geometry: "geometry", g: "geometry", topscale: "top_scale", scale: "top_scale", factor: "top_scale",
  },
  "transform.shear": {
    geometry: "geometry", g: "geometry", shearx: "shear_x", sheary: "shear_y", xshear: "shear_x", yshear: "shear_y",
  },
};

function stockRemapPort(param: GhParamInfo | undefined, index: number | undefined, direction: ParamDirection) {
  const ports = direction === "Input"
    ? [["value", "v"], ["source_domain", "source", "s"], ["target_domain", "target", "t"]]
    : [["result", "mapped", "r"], ["clipped", "c"]];
  if (!param) return ports[index ?? 0]?.[0];
  if (param.direction && param.direction !== direction) return;
  return ports.find(row=>row.includes(normKey(param.name)))?.[0] ??
    ports.find(row=>row.includes(normKey(param.nickName)))?.[0] ?? ports[ghIndexedParam(param) ?? -1]?.[0];
}

function stockArcPort(param: GhParamInfo | undefined, index: number | undefined, direction: ParamDirection) {
  const ports = direction === "Input"
    ? [["plane","p"],["radius","r"],["gh_arc_angle","angle","a"]]
    : [["curve","arc","a"],["gh_arc_length","length","l"]];
  if (!param) return ports[index ?? 0]?.[0];
  if (param.direction && param.direction !== direction) return;
  return ports.find(row=>row.includes(normKey(param.name)))?.[0] ??
    ports.find(row=>row.includes(normKey(param.nickName)))?.[0] ??
    ports[ghIndexedParam(param)??-1]?.[0];
}

function stockTypedPlane(param: GhParamInfo | undefined): PinValue | undefined {
  const tree=param&&ghPersistentData(param.element), leaves=tree&&ghFlatLeaves(tree);
  const datum=leaves?.length===1?leaves[0]:undefined;
  if (!datum || ghArchiveLabel(datum)!=="plane" || getAttrCI(datum,["type_code","type"])!=="72") return;
  const fields=datum.children.length?["ox","oy","oz","xx","xy","xz","yx","yy","yz"].map(key=>
    datum.children.find(c=>c.tag.toLowerCase()===key)?.text):datum.text.trim().split(",");
  if(fields.length!==9) return;
  const [ox,oy,oz,xx,xy,xz,yx,yy,yz]=fields.map(ghSingleNumber);
  if(ox===undefined||oy===undefined||oz===undefined||xx===undefined||xy===undefined||xz===undefined||
     yx===undefined||yy===undefined||yz===undefined) return;
  const nx=xy*yz-xz*yy,ny=xz*yx-xx*yz,nz=xx*yy-xy*yx;
  const norm=Math.hypot(nx,ny,nz);
  if(!(norm>0&&Number.isFinite(norm))) return;
  return {kind:"Plane",value:{origin:{x:ox,y:oy,z:oz},x_axis:{x:xx,y:xy,z:xz},y_axis:{x:yx,y:yy,z:yz},
    normal:{x:nx/norm,y:ny/norm,z:nz/norm}}};
}

function stockRemapLiteral(param: GhParamInfo | undefined, intervalPort: boolean): PinValue | undefined {
  const tree = param && ghPersistentData(param.element);
  const value = tree && ghFlatLeaves(tree);
  if (value?.length !== 1) return;
  const [datum] = value;
  if (intervalPort) {
    if (ghArchiveLabel(datum) !== "interval" || getAttrCI(datum, ["type_code", "type"]) !== "60") return;
    const text = datum.children.length ? ["a","b"].map(axis=>datum.children.find(c=>c.tag.toLowerCase()===axis))
      .map(c=>c && textContent(c)).join(",") : textContent(datum);
    const interval = ghLiteralInterval(text, /[ \t]*,[ \t]*/);
    if (interval) return {kind:"Interval",value:interval};
  } else if (ghArchiveLabel(datum) === "number" && !datum.children.length) {
    const n = ghSingleNumber(textContent(datum));
    if (n !== undefined) return fv(n);
  }
}

type GhNumberConsumer = PinType | "SeriesCount" | "ReverseNumbers";

function nativeReverseListPort(param: GhParamInfo | undefined, index: number | undefined, direction: ParamDirection): boolean {
  return param ? (!param.direction || param.direction === direction) &&
    [normKey(param.name), normKey(param.nickName)].some(name => name === "list" || name === "l") :
    index === undefined || index === 0;
}

function nativeDividePort(param: GhParamInfo | undefined, index: number | undefined, direction: ParamDirection) {
  const ports: [string, string[]][] = direction === "Input"
    ? [["curve", ["curve", "c"]], ["count", ["count", "n"]], ["gh_divide_kinks", ["kinks", "k"]]]
    : [["points", ["points", "p"]], ["gh_divide_tangents", ["tangents", "t"]],
      ["gh_divide_parameters", ["parameters", "t"]]];
  if (!param) return ports[index ?? 0]?.[0];
  if (param.direction && param.direction !== direction) return;
  const name = normKey(param.name);
  if (direction === "Output" && param.nickName === "t" && name !== "tangents") return "gh_divide_parameters";
  return (ports.find(([, keys]) => name && keys.includes(name)) ??
    ports.find(([, keys]) => keys.includes(normKey(param.nickName))))?.[0];
}

function nativeCullPort(param: GhParamInfo | undefined, index: number | undefined, direction: ParamDirection) {
  if (!param) return direction === "Output"
    ? (index === undefined || index === 0 ? "points" : undefined)
    : ["points", "pattern"][index ?? 0];
  if (param.direction && param.direction !== direction) return;
  const labels = [normKey(param.name), normKey(param.nickName)];
  if (labels.some(label => label === "list" || label === "l")) return "points";
  if (direction === "Input" && labels.some(label => ["cullpattern", "pattern", "p"].includes(label))) return "pattern";
}

function isStockSeriesCount(param: GhParamInfo): boolean {
  return param.direction !== "Output" && [normKey(param.name), normKey(param.nickName)]
    .some(name => name === "count" || name === "c");
}

/** For a singleton, only count a destination with a recognized GH port. */
function ghNumberConsumerType(
  spec: NodeSpec | undefined,
  component: string | undefined,
  param: GhParamInfo | undefined,
  pinId: string,
): GhNumberConsumer | undefined {
  if (!spec || !param || param.direction === "Output") return;
  const pin = spec.inputs.find(input => input.id === pinId);
  if (!pin) return;
  if ((component === GH_EXPRESSION_GUID || component === GH_EVALUATE_GUID) && spec.kind === SCALAR_EXPRESSION &&
      pinId === stockExpressionPin(component===GH_EVALUATE_GUID?"evaluate":"expression",ghIndexedParam(param)??-1,"in")) return "Float";
  const keys = [normKey(param.name), normKey(param.nickName)];
  const unitAxis = component && GH_UNIT_VECTOR_AXES.get(component);
  // The stock binary archive calls its Float operands A and B, not Base and Exponent.
  if (component === GH_POWER_GUID && spec.kind === "math.pow" && pin.pin_type === "Float" &&
      GH_POWER_INPUT_PINS[ghIndexedParam(param) ?? -1] === pinId) return "Float";
  if (component === GH_REVERSE_LIST_GUID && spec.kind === "list.reverse_float" && pinId === "values" &&
      nativeReverseListPort(param, undefined, "Input")) return "ReverseNumbers";
  if (component === GH_LIST_ITEM_GUID && spec.kind === "list.get_float" && pinId === "values" &&
      ghIndexedParam(param) === 0) return "FloatList";
  if (component === GH_SERIES_GUID && spec.kind === "list.series" && pinId === "count" && isStockSeriesCount(param)) {
    return "SeriesCount";
  }
  if (component === GH_RANGE_GUID && nativeRangeInput(param) === "count" &&
      (spec.kind === "list.domain_range" ? pinId === "steps" : spec.kind === "list.range" && pinId === "count")) {
    // Range accepts a live numeric source before checking the authored Steps.
    return "Float";
  }
  if (component && GH_TRIG_OUTPUT.has(component) && spec.kind === "math.sin_cos" &&
      pinId === "angle_deg" && nativeStockTrigInput(param)) return "Float";
  if (isStockScaleFactor(component, spec.kind, pinId)) return "Float";
  if (component === GH_DIVIDE_CURVE_GUID && spec.kind === "list.curve_divide" &&
      nativeDividePort(param, undefined, "Input") === "count") return "Float";
  const mapped =
    matchPinByParam([pin], param) ||
    (component === GH_CONSTRUCT_DOMAIN_GUID && nativeDomainPort(component, param) === pinId) ||
    keys.some(key => TRANSFORM_TARGET_PINS[spec.kind]?.[key] === pinId) ||
    (unitAxis === pinId && spec.kind === "math.make_vec3" && nativeUnitVectorFactor(param)) ||
    // Stock List Length names its only input List/L, not "values".
    (component === "1817fd29-20ae-4503-b542-f0fb651e67d7" && spec.kind === "list.length" &&
      pinId === "values" && keys.some(key => key === "list" || key === "l"));
  return mapped ? pin.pin_type : undefined;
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
  relayGuid?: string;
  relaySourceIndex?: number;
  relaySourceIndexText?: string;
  targetGuid: string;
  targetParam?: GhParamInfo;
  sourceParam?: GhParamInfo;
  sourceIndex?: number;
  targetIndex?: number;
  sourceIndexText?: string;
  targetIndexText?: string;
  explicit?: boolean;
}

// SourceIndex belongs to that indexed Source record, not to the parameter
// as a whole. Most stock archives write the source's socket GUID directly.
function expressionEmbeddedSources(param: GhParamInfo) {
  const entries = ghArchiveEntries(param.element);
  const rows = entries.filter(child => ghArchiveLabel(child) === "source");
  const indices = entries.filter(child => ghArchiveLabel(child) === "sourceindex");
  const resolved = rows.flatMap((row, i) => {
    const index = getAttrCI(row, ["index"]);
    const positional = indices[i];
    const port = index === undefined ? positional : indices.find(other => getAttrCI(other, ["index"]) === index) ??
      (positional && getAttrCI(positional, ["index"]) === undefined ? positional : undefined);
    return parseGuidList(textContent(row)).map(sourceGuid => ({
      sourceGuid: cleanGuid(sourceGuid), sourceIndexText: port ? textContent(port) : undefined,
    }));
  });
  const mutable = new Set(resolved.map(row => row.sourceGuid.toLowerCase()));
  for (const sourceGuid of param.sources) {
    if (!mutable.has(sourceGuid.toLowerCase())) resolved.push({sourceGuid, sourceIndexText: undefined});
  }
  return resolved;
}

function validExpressionIndex(text: string | undefined, fallback: number | undefined) {
  if (text === undefined) return fallback === undefined || Number.isSafeInteger(fallback) && fallback >= 0;
  return /^\d+$/.test(text.trim()) && Number.isSafeInteger(Number(text));
}

function readWireCandidates(root: XNode, componentObjects: readonly GhObjectInfo[]): WireCandidate[] {
  const candidates: WireCandidate[] = [];
  for (const obj of componentObjects) {
    if (!obj.instanceGuid) continue;
    if (obj.componentGuid.toLowerCase() === GH_CURVE_PARAM_GUID) {
      const scope = obj.element.children.find(child => ghArchiveLabel(child) === "container") ?? obj.element;
      for (const item of ghArchiveEntries(scope).filter(child => ghArchiveLabel(child) === "source")) {
        for (const guid of parseGuidList(textContent(item))) {
          candidates.push({sourceGuid:cleanGuid(guid), targetGuid:obj.instanceGuid});
        }
      }
    }
    for (const param of obj.params) {
      if (param.direction === "Output") continue;
      if ([GH_EXPRESSION_GUID, GH_CULL_PATTERN_GUID, GH_MOVE_GUID, GH_WEAVE_GUID].includes(obj.componentGuid.toLowerCase())) {
        for (const row of expressionEmbeddedSources(param)) candidates.push({
          ...row, sourceIndex: row.sourceIndexText === undefined ? undefined : Number(row.sourceIndexText),
          targetGuid: obj.instanceGuid, targetParam: param,
        });
      } else {
        for (const sourceGuid of param.sources) candidates.push({sourceGuid, targetGuid: obj.instanceGuid, targetParam: param});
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
    if (!fromGuid && !toGuid) continue;
    const sourceIndexText = getAttrCI(el, ["SourceIndex", "FromIndex", "OutputIndex"]) ??
      getNamedValue(lookup, ["SourceIndex", "FromIndex"]);
    const targetIndexText = getAttrCI(el, ["TargetIndex", "ToIndex", "InputIndex"]) ??
      getNamedValue(lookup, ["TargetIndex", "ToIndex"]);
    candidates.push({
      sourceGuid: cleanGuid(fromGuid ?? ""), targetGuid: cleanGuid(toGuid ?? ""),
      sourceIndex: parseFirstNumber(sourceIndexText), targetIndex: parseFirstNumber(targetIndexText),
      sourceIndexText, targetIndexText, explicit: true,
    });
  }

  return candidates;
}

function isPlainGhRelay(obj: GhObjectInfo): boolean {
  if (obj.componentGuid.toLowerCase() !== GH_RELAY_GUID) return false;
  const mapping = normKey(getNamedValue(obj.lookup, ["DataMapping", "Mapping"]) ?? "");
  if (mapping && mapping !== "0" && mapping !== "none") return false;
  if (["Reverse", "Simplify", "Flatten", "Graft"].some(k => {
    const value = obj.lookup.get(normKey(k));
    return value !== undefined && parseBoolText(value) !== false;
  })) return false;
  const pending = [obj.element];
  while (pending.length) {
    const node = pending.pop()!;
    if (normKey(getAttrCI(node, ["name"]) ?? node.tag) === "persistentdata" &&
        node.children.some(child => normKey(getAttrCI(child, ["name"]) ?? child.tag) !== "count" ||
          Number(child.text) !== 0)) return false;
    pending.push(...node.children);
  }
  return true;
}

function nativeLoftInput(param: GhParamInfo | undefined, index?: number): "curves" | "options" | undefined {
  if (!param) return index !== undefined && index === 1 ? "options" : index === undefined || index === 0 ? "curves" : undefined;
  const names = [normKey(param.name), normKey(param.nickName)];
  if (names.some(n => n === "options" || n === "loftoptions" || n === "o")) return "options";
  if (names.some(n => n === "curves" || n === "sectioncurves" || n === "curve" || n === "c")) return "curves";
  return undefined;
}

function nativeSphereInput(param: GhParamInfo | undefined, index?: number): "center" | "radius" | undefined {
  if (!param) return index === 0 ? "center" : index === 1 ? "radius" : undefined;
  const names = [normKey(param.name), normKey(param.nickName)];
  if (names.some(name => name === "base" || name === "b")) return "center";
  if (names.some(name => name === "radius" || name === "r")) return "radius";
  return undefined;
}

function nativeRangeInput(param: GhParamInfo | undefined, index?: number): "domain" | "count" | undefined {
  if (!param) return index === 0 ? "domain" : index === 1 ? "count" : undefined;
  if (param.direction === "Output") return undefined;
  const keys = [normKey(param.name), normKey(param.nickName)];
  if (keys.some(key => ["domain", "interval", "range", "d", "r"].includes(key))) return "domain";
  if (keys.some(key => ["steps", "stepcount", "number", "n", "count"].includes(key))) return "count";
  return undefined;
}

function nativeDomainPort(
  component: string | undefined, param: GhParamInfo | undefined, index?: number,
): "domain" | "start" | "end" | "steps" | undefined {
  if (param?.direction === "Output") return;
  const names = param ? [normKey(param.name), normKey(param.nickName)] : [];
  const is = (...labels: string[]) => names.some(name => labels.includes(name));
  if (component === GH_RANGE_GUID) {
    const input = nativeRangeInput(param, index);
    return input === "count" ? "steps" : input;
  }
  if (component === GH_CONSTRUCT_DOMAIN_GUID) {
    if (param ? is("domainstart", "start", "a") : index === 0) return "start";
    if (param ? is("domainend", "end", "b") : index === 1) return "end";
  }
  if (component === GH_DECONSTRUCT_DOMAIN_GUID &&
      (param ? is("domain", "interval", "i", "d") : index === undefined || index === 0)) return "domain";
}

function nativeDomainOutput(
  component: string, param: GhParamInfo | undefined, index?: number,
): "domain" | "start" | "end" | undefined {
  if (param?.direction === "Input") return;
  const names = param ? [normKey(param.name), normKey(param.nickName)] : [];
  const is = (...labels: string[]) => names.some(name => labels.includes(name));
  if (component === GH_CONSTRUCT_DOMAIN_GUID) {
    if (param ? is("domain", "interval", "i", "d") : index === undefined || index === 0) return "domain";
  }
  if (component === GH_DECONSTRUCT_DOMAIN_GUID) {
    if (param ? is("domainstart", "start", "s") : index === 0) return "start";
    if (param ? is("domainend", "end", "e") : index === 1) return "end";
  }
}

function nativeUnitVectorFactor(param: GhParamInfo | undefined, index?: number): boolean {
  return param
    ? [normKey(param.name), normKey(param.nickName)].some(name => name === "factor" || name === "f")
    : index === undefined || index === 0;
}

function ghArchiveLabel(node: XNode): string {
  return normKey(getAttrCI(node, ["name"]) ?? node.tag);
}

function ghPersistentData(root: XNode): XNode | undefined {
  const pending = [root];
  while (pending.length) {
    const node = pending.pop()!;
    if (ghArchiveLabel(node) === "persistentdata") return node;
    pending.push(...node.children);
  }
  return undefined;
}

// Only lower the small, documented scalar transform witnessed on the stock
// Range Steps socket. This is a native Subtraction node, not an expression
// interpreter. The original text is retained for a lossless GHX re-export.
function rangeStepsSubtractOne(param: GhParamInfo): string | undefined {
  const fields = ghArchiveEntries(param.element);
  const expressions = fields.filter(item => ghArchiveLabel(item) === "internalexpression");
  const [expression] = expressions;
  if (expressions.length !== 1 || expression.children.length ||
      getAttrCI(expression, ["type_code", "type", "typecode"]) !== "10") return;
  const lookup = itemLookup(param.items);
  const mapping = lookup.get("datamapping");
  if (lookup.get("sourcecount") !== "1" || expressionEmbeddedSources(param).length !== 1 ||
      (mapping !== undefined && mapping !== "0") || hasGhTreeModifiers(param.items)) return;
  const text = textContent(expression);
  return /^[ \t]*x[ \t]*-[ \t]*1[ \t]*$/.test(text) ? text : undefined;
}

// GH_IO wraps children in XML <chunks>/<items>; binary has the same
// ordered entries directly.
function ghArchiveEntries(node: XNode): XNode[] {
  return node.children.flatMap(child =>
    ["chunks", "items"].includes(child.tag.toLowerCase()) ? ghArchiveEntries(child) : [child]);
}

/** Keep only this standalone parameter's own conventional stored GH tree.
 * A fallback component never gains an evaluator by owning archive data.
 */
function ghOpaqueParameterData(object: XNode): XNode | undefined {
  const containers = ghArchiveEntries(object).filter(child => ghArchiveLabel(child) === "container");
  if (containers.length !== 1) return;
  const trees = ghArchiveEntries(containers[0]).filter(child => ghArchiveLabel(child) === "persistentdata");
  if (trees.length !== 1) return;
  const [tree] = trees;
  const structural = (node: XNode, key: string) => ghArchiveLabel(node) === key &&
    (node.tag.toLowerCase() !== "item" || getAttrCI(node, ["name"]) === undefined);
  const field = (node: XNode, key: string) => node.tag.toLowerCase() === "item" && ghArchiveLabel(node) === key && !node.children.length;
  const datum = (node: XNode) => node.tag.toLowerCase() === "item" &&
    node.children.every(part => part.children.length === 0 && !["chunk", "archive", "object"].includes(part.tag.toLowerCase()));
  // Scope to tree/branch/leaf records, including empty branches, rather
  // than storing a whole Container, another object, or nested document.
  return ghArchiveEntries(tree).every(branch => field(branch, "count") ||
    (structural(branch, "branch") && ghArchiveEntries(branch).every(leaf =>
      field(leaf, "count") || field(leaf, "path") || (structural(leaf, "item") && ghArchiveEntries(leaf).every(datum)))))
    ? tree : undefined;
}

function ghDataHasMultipleValues(tree: XNode): boolean {
  const entries = ghArchiveEntries;
  const countValues = (node: XNode) => entries(node).filter(child =>
    ghArchiveLabel(child) === "item" || (child.tag.toLowerCase() === "item" &&
      ["plane", "coordinate", "value", "point", "number"].includes(ghArchiveLabel(child)))).length;
  const branches = entries(tree).filter(child => ghArchiveLabel(child) === "branch");
  if (!branches.length) return countValues(tree) > 1;
  let count = 0;
  for (const branch of branches) {
    const declared = entries(branch).find(child => ghArchiveLabel(child) === "count");
    count += Math.max(declared ? Number(textContent(declared)) || 0 : 0, countValues(branch));
    if (count > 1) return true;
  }
  return false;
}

function ghSingleNumber(raw: string | undefined): number | undefined {
  const text = raw?.trim();
  if (!text || !/^[+-]?(?:\d+\.?\d*|\.\d+)(?:e[+-]?\d+)?$/i.test(text)) return undefined;
  const value = Number(text);
  return Number.isFinite(value) ? value : undefined;
}

function ghIndexedParam(param: GhParamInfo): number | undefined {
  const index = getAttrCI(param.element, ["index"]);
  return index !== undefined && /^(0|[1-9]\d*)$/.test(index) ? Number(index) : undefined;
}

function ghScalarExpression(obj: GhObjectInfo, literal: string | undefined, hasWire: (p: GhParamInfo) => boolean, offset = 0) {
  if (literal === undefined) return;
  const lists = pinListsFor(obj), { outputs } = lists;
  const inputs = lists.inputs.filter(p => !offset || ghIndexedParam(p)! >= offset);
  if (inputs.length > 2 || outputs.length !== 1 || ghIndexedParam(outputs[0]) !== 0 ||
      !outputs[0].guid || inputs.some(p => !p.guid || ghIndexedParam(p) === undefined)) return;
  const changesTree = (param: GhParamInfo) => {
    const items = collectItems(param.element,{skipParams:true,skipNestedObjects:true,skipPersistentData:true});
    const lookup = itemLookup(items);
    return hasGhTreeModifiers(items) || !!lookup.get("expression") ||
      ["reverse", "simplify", "flatten"].some(key => parseBoolText(lookup.get(key)) === true);
  };
  const outputLookup = itemLookup(outputs[0].items);
  const outputMapping = normKey(getNamedValue(outputLookup, ["DataMapping", "Mapping"]) ?? "");
  if (changesTree(outputs[0]) || (outputMapping && !["0", "none"].includes(outputMapping))) return;
  const ordered = [...inputs].sort((a, b) => ghIndexedParam(a)! - ghIndexedParam(b)!);
  if (ordered.some((p, i) => ghIndexedParam(p) !== i + offset) ||
      new Set([...ordered, ...outputs].map(p => p.guid.toLowerCase())).size !== ordered.length + 1) return;

  const slots = ordered.map(p => (p.nickName || p.name.replace(/^Variable\s+/i, "")).trim());
  const names = new Set(slots.map(name => name.toLowerCase()));
  if (names.size !== slots.length || slots.some(name => !/^[A-Za-z_][A-Za-z_0-9]*$/.test(name))) return;
  // Classify the scalar dialect only. Syntax, precedence, and numeric
  // evaluation belong to Rust; a textual function must stay unmapped.
  const token = /[ \t\r\n]+|(?:[0-9]+\.?[0-9]*|\.[0-9]+)(?:[eE][+-]?[0-9]+)?|([A-Za-z_][A-Za-z_0-9]*)|[()+*/^-]/gy;
  const referenced = new Set<string>();
  for (let at = 0; at < literal.length;) {
    token.lastIndex = at;
    const found = token.exec(literal);
    if (!found) return;
    at = token.lastIndex;
    if (found[1]) {
      const name = found[1].toLowerCase();
      if (!names.has(name) || /^\s*\(/.test(literal.slice(at))) return;
      referenced.add(name);
    }
  }
  if (!literal.trim()) return;

  const literals = ordered.map(param => {
    if (hasWire(param) || param.sources.length || (parseFirstNumber(itemLookup(param.items).get("sourcecount")) ?? 0) > 0) return undefined;
    const tree = ghPersistentData(param.element);
    const branch = tree && ghArchiveEntries(tree).filter(child => ghArchiveLabel(child) === "branch");
    const stored = branch?.length === 1 && ghArchiveEntries(branch[0]).filter(child => ghArchiveLabel(child) === "item");
    const datum = stored && stored.length === 1 ? ghArchiveEntries(stored[0]) : undefined;
    if (datum?.length === 1 && ghArchiveLabel(datum[0]) === "number" && datum[0].children.length === 0) {
      const type = getAttrCI(datum[0], ["type_code", "type", "typecode"]);
      const raw = datum[0].text.trim();
      if (type === "4") {
        if (!/^[+-]?\d+$/.test(raw)) return undefined;
        const integer = BigInt(raw);
        const value = Number(integer);
        return Number.isFinite(value) && BigInt(value) === integer ? value : undefined;
      }
      if (type === "3" || type === "5" || type === "6") return ghSingleNumber(raw);
    }
    return undefined;
  });
  const used = ordered.filter((_, i) => referenced.has(slots[i].toLowerCase()));
  if (used.some(p => changesTree(p) || (!hasWire(p) && !p.sources.length &&
      (parseFirstNumber(itemLookup(p.items).get("sourcecount")) ?? 0) === 0 && literals[ordered.indexOf(p)] === undefined))) return;
  return { slots, literals, used };
}

function ghLiteralInterval(
  text: string | undefined, separator: RegExp, allowOneEndpoint = false,
): { start: number; end: number } | undefined {
  if (text === undefined || /[\r\n]/.test(text)) return;
  const items = text.trim().split(separator);
  const first = ghSingleNumber(items[0]);
  const second = ghSingleNumber(items[1]);
  if (first === undefined) return;
  if (items.length === 1 && allowOneEndpoint) return { start: 0, end: first };
  if (items.length === 2 && second !== undefined) return { start: first, end: second };
}

function ghNumberDataIsLiteral(obj: GhObjectInfo): boolean {
  const mapping = normKey(obj.lookup.get("datamapping") ?? obj.lookup.get("mapping") ?? "");
  return !((parseFirstNumber(obj.lookup.get("sourcecount")) ?? 0) > 0) &&
    (!mapping || mapping === "0" || mapping === "none") && !obj.lookup.get("expression") &&
    !["reverse", "simplify", "flatten", "graft"].some(k => parseBoolText(obj.lookup.get(k)) === true);
}

function ghNumberCount(parent: XNode): number | undefined {
  const field = ghArchiveEntries(parent).find(child => ghArchiveLabel(child) === "count");
  return field ? Number(textContent(field)) : undefined;
}

function ghNumberBranchValues(branch: XNode): number[] | undefined {
  const children = ghArchiveEntries(branch);
  const items = children.filter(child => ghArchiveLabel(child) === "item");
  if (children.some(child => !["item", "count", "path"].includes(ghArchiveLabel(child)))) return;
  const itemCount = ghNumberCount(branch);
  if (itemCount !== undefined && itemCount !== items.length) return;

  // GH_IO can serialize the item chunks by index rather than textual order.
  const index = (item: XNode) => Number(getAttrCI(item, ["index"]) ?? -1);
  if (items.some(item => index(item) !== -1)) {
    items.sort((a, b) => index(a) - index(b));
    if (items.some((item, i) => index(item) !== i)) return;
  }
  const values: number[] = [];
  for (const item of items) {
    const [datum, ...extra] = ghArchiveEntries(item);
    if (!datum || extra.length || datum.children.length || ghArchiveLabel(datum) !== "number") return;
    const type = getAttrCI(datum, ["type_code", "type", "typecode"]);
    if (type !== undefined && type !== "6") return;
    const value = ghSingleNumber(datum.text);
    if (value === undefined) return;
    values.push(value);
  }
  return values;
}

/** Interpret one complete, unmodified GH_Number branch, not a flattened tree. */
function ghLiteralNumberValues(obj: GhObjectInfo, tree: XNode): number[] | undefined {
  if (!ghNumberDataIsLiteral(obj)) return;
  const root = ghArchiveEntries(tree);
  const branches = root.filter(child => ghArchiveLabel(child) === "branch");
  const declared = ghNumberCount(tree);
  if (root.some(child => !["branch", "count"].includes(ghArchiveLabel(child)))) return;
  if (!branches.length && declared === 0) return [];
  if (branches.length !== 1 || (declared !== undefined && declared !== 1)) return;
  return ghNumberBranchValues(branches[0]);
}

function ghTreePath(value: unknown): value is number[] {
  return Array.isArray(value) && value.every(n => Number.isInteger(n) && n >= -2147483648 && n <= 2147483647);
}

function ghNumberTreeProjection(marker: string | undefined) {
  if (!marker?.startsWith("2:")) return;
  let rows: unknown;
  try { rows = JSON.parse(marker.slice(2)); } catch { return; }
  if (!Array.isArray(rows)) return;
  const paths = new Map<string, {path: number[]; order: number}>();
  const originals = new Set<string>();
  for (const [order, row] of rows.entries()) {
    if (!Array.isArray(row) || row.length < 1 || row.length > 2) return;
    const [stock, path = stock] = row;
    if (!ghTreePath(stock) || !stock.length || stock.some(n => n < 0) || !ghTreePath(path)) return;
    const key = stock.join(";"), original = path.join(";");
    if (paths.has(key) || originals.has(original)) return;
    originals.add(original);
    paths.set(key, {path, order});
  }
  return paths;
}

/** Keep duplicate version fields in the object's authored order. */
function ghNumberTreeMarkers(object: XNode): string[] {
  return ghArchiveEntries(object).flatMap(child =>
    ghArchiveLabel(child) === "container" ? ghArchiveEntries(child) : [child]
  ).filter(child => ghArchiveLabel(child) === "tomo3dnumbertree").map(textContent);
}

/** Stock multi-branch or explicitly authored TOMO3D tree; never flatten. */
function ghLiteralNumberTree(obj: GhObjectInfo, tree: XNode, marker: string | undefined): BlueprintTreeBranch<number>[] | undefined {
  if (!ghNumberDataIsLiteral(obj)) return;
  const root = ghArchiveEntries(tree);
  const branches = root.filter(child => ghArchiveLabel(child) === "branch");
  const declared = ghNumberCount(tree);
  const marked = marker?.match(/^1(?::(0|[1-9]\d*))?$/);
  const emptyIndex = marked?.[1] === undefined ? -1 : Number(marked[1]);
  const projection = ghNumberTreeProjection(marker);
  if ((marker !== undefined && !marked && !projection) || (marker === undefined && branches.length < 2) ||
      emptyIndex >= branches.length || (projection && projection.size !== branches.length) ||
      (declared !== undefined && declared !== branches.length) ||
      root.some(child => !["branch", "count"].includes(ghArchiveLabel(child)))) return;
  // An indexed GH_IO tree can serialize branches independently of textual order.
  const index = (node: XNode) => Number(getAttrCI(node, ["index"]) ?? -1);
  if (branches.some(b => index(b) !== -1)) {
    branches.sort((a,b) => index(a)-index(b));
    if (branches.some((b,i) => index(b) !== i)) return;
  }
  const result: BlueprintTreeBranch<number>[] = [];
  const stockPaths = new Set<string>();
  for (const [i, branch] of branches.entries()) {
    const rawPath = ghArchiveEntries(branch).find(n => ghArchiveLabel(n) === "path");
    const raw = rawPath && textContent(rawPath).trim();
    const items = ghNumberBranchValues(branch);
    if (!raw || !/^\{-?\d+(?:;-?\d+)*\}$/.test(raw) || !items) return;
    const stockPath = raw.slice(1,-1).split(";").map(Number);
    if (!ghTreePath(stockPath)) return;
    const key = stockPath.join(";");
    if (stockPaths.has(key) || (i === emptyIndex && stockPath.length !== 1)) return;
    stockPaths.add(key);
    if (projection) {
      const authored = projection.get(key);
      if (!authored) return;
      result[authored.order] = {path: authored.path, items};
    } else {
      result.push({path: i === emptyIndex ? [] : stockPath, items});
    }
  }
  return result;
}

/** An unflattened literal in one stored branch, in native item-index order. */
function ghFlatLeaves(tree: XNode): XNode[] | undefined {
  const count = (parent: XNode) => {
    const field = ghArchiveEntries(parent).find(child => ghArchiveLabel(child) === "count");
    return field ? Number(textContent(field)) : undefined;
  };
  const root = ghArchiveEntries(tree);
  const branches = root.filter(child => ghArchiveLabel(child) === "branch");
  if (root.some(child => !["branch", "count"].includes(ghArchiveLabel(child)))) return;
  const declared = count(tree);
  if (!branches.length && declared === 0) return [];
  if (branches.length !== 1 || (declared !== undefined && declared !== 1)) return;
  const branch = branches[0];
  const rows = ghArchiveEntries(branch);
  if (rows.some(child => !["item", "count", "path"].includes(ghArchiveLabel(child)))) return;
  const items = rows.filter(child => ghArchiveLabel(child) === "item");
  const n = count(branch);
  if (n !== undefined && n !== items.length) return;
  const index = (item: XNode) => Number(getAttrCI(item, ["index"]) ?? -1);
  if (items.some(item => index(item) !== -1)) {
    items.sort((a,b) => index(a) - index(b));
    if (items.some((item,i) => index(item) !== i)) return;
  }
  const leaves: XNode[] = [];
  for (const item of items) {
    const [leaf, ...extra] = ghArchiveEntries(item);
    if (!leaf || extra.length) return;
    leaves.push(leaf);
  }
  return leaves;
}

function ghStoredCullMask(tree: XNode): boolean[] | undefined {
  const leaves = ghFlatLeaves(tree);
  if (!leaves) return;
  const mask: boolean[] = [];
  for (const leaf of leaves) {
    if (leaf.children.length || ghArchiveLabel(leaf) !== "boolean") return;
    const type = getAttrCI(leaf, ["type_code", "type", "typecode"]);
    if (type !== undefined && type !== "1") return;
    const flag = blueprintBooleanToken(textContent(leaf));
    if (flag === null) return;
    mask.push(flag);
  }
  return mask;
}

function ghStoredWeavePattern(tree: XNode) {
  const leaves = ghFlatLeaves(tree);
  if (!leaves?.length) return;
  const bits: string[] = [];
  for (const leaf of leaves) {
    const type = getAttrCI(leaf, ["type_code", "type", "typecode"]);
    const value = textContent(leaf).trim();
    if (leaf.children.length || ghArchiveLabel(leaf) !== "number" || type !== "3" || !/^[01]$/.test(value)) return;
    bits.push(value);
  }
  return bits.join(",");
}

function stockPointPort(component: string, param: GhParamInfo | undefined, explicit: number | undefined, direction: ParamDirection) {
  const ports: [string,string[]][] = component === GH_WEAVE_GUID
    ? (direction === "Input" ? [["pattern",["pattern","p"]],["list_a",["stream0","0"]],["list_b",["stream1","1"]]]
      : [["points",["weave","w"]]])
    : (direction === "Input" ? [["points",["geometry","g"]],["offset",["motion","t"]]]
      : [["points",["geometry","g"]]]);
  if (!param) return explicit === undefined ? (direction === "Output" ? ports[0]?.[0] : undefined) : ports[explicit]?.[0];
  if (param.direction && param.direction !== direction) return;
  const labels = [normKey(param.name), normKey(param.nickName)];
  const ordinal = ghIndexedParam(param);
  if (explicit !== undefined && ordinal !== undefined && explicit !== ordinal) return;
  const index = ordinal ?? explicit ?? ports.findIndex(([, names]) => labels.some(label => names.includes(label)));
  const row = ports[index];
  return row && labels.some(label => row[1].includes(label)) ? row[0] : undefined;
}

function ghStoredMoveOffset(tree: XNode) {
  const leaves = ghFlatLeaves(tree);
  if (leaves?.length !== 1) return;
  const leaf = leaves[0];
  if (ghArchiveLabel(leaf) !== "vector" || getAttrCI(leaf, ["type_code","type","typecode"]) !== "51") return;
  return vecFromItemElement(leaf);
}

const GH_NATIVE_LOFT_GUID = "a7a41d0a-2188-4f7a-82cc-1a2c4e4ec850";

type GhWireOwner = { obj: GhObjectInfo; param: GhParamInfo };

function hasGhTreeModifiers(items: Map<string, string[]>): boolean {
  const lookup = itemLookup(items);
  const mapping = normKey(getNamedValue(lookup, ["DataMapping", "Mapping"]) ?? "");
  // Flat/no mapping are equivalent for the one-branch inputs accepted here.
  // A graft or several authored branch paths must never become one loft.
  return !!(mapping && !["0", "1", "none", "flatten", "flat"].includes(mapping)) ||
    parseBoolText(lookup.get("graft")) === true ||
    (items.get("Path")?.length ?? 0) > 1;
}

function hasMultiItemGhData(element: XNode): boolean {
  const stack = [element];
  while (stack.length) {
    const node = stack.pop()!;
    const label = normKey(getAttrCI(node, ["name"]) ?? node.tag);
    if (label === "branch") {
      const items = itemLookup(collectItems(node, { skipParams: true, skipNestedObjects: true }));
      if ((parseFirstNumber(items.get("count")) ?? 0) > 1) return true;
    }
    stack.push(...node.children);
  }
  return false;
}

const flatListPinTypes = new Set<PinType>(["FloatList", "Vec3List", "CurveList", "GeometryList"]);

function nativeLoftOptions(loft: GhObjectInfo) {
  const options = pinListsFor(loft).inputs.find(p => nativeLoftInput(p) === "options");
  const values = itemLookup(options?.items ?? new Map());
  // Rhino LoftType.Normal (0) uses chord length; Uniform (5) uses uniform stations.
  // https://developer.rhino3d.com/api/rhinocommon/type/rhino.geometry.lofttype/
  const mode = (values.get("lofttype") ?? values.get("value") ?? "0").trim().toLowerCase();
  const spacing = mode === "5" || mode === "uniform" ? "uniform" :
    ["0","normal","default"].includes(mode) ? "chord" : undefined;
  return { values, spacing };
}

function nativeLoftUnsupported(
  loft: GhObjectInfo,
  incoming: ReadonlyMap<GhObjectInfo, WireCandidate[]>,
  objectByGuid: ReadonlyMap<string, GhObjectInfo>,
  paramOwnerByGuid: ReadonlyMap<string, GhWireOwner>,
  specByKind: ReadonlyMap<string, NodeSpec>,
  upstreamLiterals: GhUpstreamLiteralResolver,
): string | undefined {
  const guid = loft.componentGuid || cleanGuid(getNamedValue(loft.lookup, ["GUID"]) ?? "");
  if (guid && guid.toLowerCase() !== GH_NATIVE_LOFT_GUID)
    return "This is not the stock Grasshopper Loft component.";

  const inputs = pinListsFor(loft).inputs;
  const loftWires = incoming.get(loft) ?? [];
  if (loftWires.some(w => nativeLoftInput(
    w.targetParam ?? paramOwnerByGuid.get(cleanGuid(w.targetGuid).toLowerCase())?.param, w.targetIndex,
  ) === "options")) return "Live Loft Options are preserved but not yet evaluated.";
  const { values, spacing } = nativeLoftOptions(loft);
  const flag = (name: string) => values.has(name) && parseBoolText(values.get(name)) !== false;
  const choice = (name: string) => values.has(name) && values.get(name)?.trim() !== "0";
  if (!spacing || flag("adjust") || flag("closed") || choice("loftends") || choice("loftsimp"))
    return "This Loft uses non-default options not represented by the native open loft.";

  const curves = inputs.find(p => nativeLoftInput(p) === "curves");
  const mapping = normKey(getNamedValue(itemLookup(curves?.items ?? new Map()), ["DataMapping", "Mapping"]) ?? "");
  if (mapping !== "1" && mapping !== "flatten" && mapping !== "flat") {
    const paths = new Set<string>();
    for (const w of incoming.get(loft) ?? []) {
      const source = paramOwnerByGuid.get(cleanGuid(w.sourceGuid).toLowerCase())?.param;
      for (const path of source?.items.get("Path") ?? []) paths.add(path);
    }
    if (paths.size > 1)
      return "The Loft sources author different Grasshopper branch paths; they were not flattened.";
  }

  const visited = new Set<GhObjectInfo>();
  const pending = [loft];
  while (pending.length) {
    const obj = pending.pop()!;
    if (visited.has(obj)) continue;
    visited.add(obj);
    if (hasGhTreeModifiers(obj.items) || obj.params.some(p => hasGhTreeModifiers(p.items)))
      return "Grasshopper grafted or multi-branch Loft data is preserved, not flattened into one surface.";
    const upstreamWires = incoming.get(obj) ?? [];
    if (obj !== loft) {
      const mapped = chooseKind(obj, upstreamLiterals);
      const spec = mapped.mapped ? specByKind.get(mapped.kind) : undefined;
      // Absence of an explicit graft does not make a dynamically produced
      // tree or list one branch. Only the scalar chain (one item per wire)
      // and a known ordered native collector are convertible here.
      if (!spec || (spacing === "chord" && mapped.kind === "list.collect_curves") || (mapped.kind !== "list.collect_curves" &&
          ([...spec.inputs, ...spec.outputs].some(p => flatListPinTypes.has(p.pin_type)) ||
            hasMultiItemGhData(obj.element)))) {
        return "The Loft has an upstream list or unknown Grasshopper data shape. Its section wires were preserved without flattening.";
      }
      const used = new Map<string, string>();
      for (const w of upstreamWires) {
        const target = w.targetParam ?? paramOwnerByGuid.get(cleanGuid(w.targetGuid).toLowerCase())?.param;
        const slot = target?.guid || target?.name || String(w.targetIndex ?? 0);
        const source = cleanGuid(w.sourceGuid).toLowerCase();
        if (used.has(slot) && used.get(slot) !== source) {
          return "A scalar Loft dependency receives several items; the Grasshopper matching paths were preserved without flattening.";
        }
        used.set(slot, source);
      }
      if (mapped.kind === "curve.line" && obj.items.has("Line")) {
        const {start, end}=buildMappedParams(obj, mapped.kind, spec);
        if (!start || !end) return "An internalized Line is not represented by editable start and end values.";
      }
    }
    for (const w of upstreamWires) {
      const source = cleanGuid(w.sourceGuid).toLowerCase();
      const upstream = paramOwnerByGuid.get(source)?.obj ?? objectByGuid.get(source);
      if (!upstream) return "A Loft dependency is missing. Its other sections were not combined into a partial surface.";
      pending.push(upstream);
    }
  }
  return undefined;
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

  const authoredWires = readWireCandidates(root, componentObjects);
  const knownSources = new Set(componentObjects.map(obj => obj.instanceGuid.toLowerCase()).filter(Boolean));
  for (const [id, owner] of paramOwnerByGuid) {
    if (owner.param.direction !== "Input") knownSources.add(id);
  }
  const relayRoots = resolveGhRelaySources(authoredWires,
    new Set(componentObjects.filter(isPlainGhRelay).map(obj => obj.instanceGuid.toLowerCase()).filter(Boolean)),
    knownSources, id => {
      const owner = paramOwnerByGuid.get(id);
      const obj = owner?.obj ?? objectByGuid.get(id);
      if (!obj || owner?.param.direction === "Input") return false;
      const outputs = pinListsFor(obj).outputs;
      // A stock slider is itself the serialized output: no child port.
      if (outputs.length !== 1 && !(outputs.length === 0 &&
          obj.componentGuid.toLowerCase() === GH_SLIDER_GUID)) return false;
      if (owner && outputs[0] !== owner.param) return false;
      const component = obj.componentGuid.toLowerCase();
      if (component === GH_NUMBER_PARAM_GUID || component === GH_PANEL_GUID) return outputs.length === 1;
      const { kind, mapped } = chooseKind(obj);
      return mapped && specByKind.get(kind)?.outputs.filter(pin => pin.pin_type !== "Exec").length === 1;
    });
  const candidates = authoredWires.flatMap(wire => {
    if (relayRoots.has(wire.targetGuid.toLowerCase())) return [];
    const source = relayRoots.get(wire.sourceGuid.toLowerCase());
    return [source ? {
      ...wire,
      relayGuid: wire.sourceGuid.toLowerCase(),
      relaySourceIndex: wire.sourceIndex,
      relaySourceIndexText: wire.sourceIndexText,
      sourceGuid: source.sourceGuid,
      sourceIndex: source.sourceIndex,
      sourceIndexText: source.sourceIndexText,
      sourceParam: source.sourceParam,
    } : wire];
  });
  const incoming = new Map<GhObjectInfo, WireCandidate[]>();
  for (const w of candidates) {
    const key = cleanGuid(w.targetGuid).toLowerCase();
    const target = paramOwnerByGuid.get(key)?.obj ?? objectByGuid.get(key);
    if (!target) continue;
    const rows = incoming.get(target) ?? [];
    rows.push(w);
    incoming.set(target, rows);
  }

  const paramOwner = (guid: string) => paramOwnerByGuid.get(cleanGuid(guid).toLowerCase());
  const objectOwner = (guid: string) => paramOwner(guid)?.obj ?? objectByGuid.get(cleanGuid(guid).toLowerCase());
  const expressionTarget = (obj: GhObjectInfo, wire: WireCandidate) => {
    const inputs = pinListsFor(obj).inputs;
    const port = wire.targetParam ?? paramOwner(wire.targetGuid)?.param;
    if (port && inputs.includes(port)) return port;
    if (port) return;
    if (wire.targetIndex === undefined) return inputs.length === 1 ? inputs[0] : undefined;
    return inputs.find(p => ghIndexedParam(p) === wire.targetIndex);
  };
  const relayOutput = (raw: string | undefined, index: number | undefined) =>
    validExpressionIndex(raw, index) && (index ?? 0) === 0;
  // An explicit wrong intermediate Relay outlet is also lost when the
  // transparent route exposes its final source. Keep that fact for numeric reads.
  const wrongRelays = new Set<string>();
  const downstreamRelays = new Map<string, string[]>();
  for (const wire of authoredWires) {
    const from = wire.sourceGuid.toLowerCase();
    const to = wire.targetGuid.toLowerCase();
    if (!relayRoots.has(from) || !relayRoots.has(to)) continue;
    const followers = downstreamRelays.get(from) ?? [];
    followers.push(to);
    downstreamRelays.set(from, followers);
    if (!relayOutput(wire.sourceIndexText, wire.sourceIndex)) wrongRelays.add(to);
  }
  for (const id of wrongRelays) for (const to of downstreamRelays.get(id) ?? []) wrongRelays.add(to);
  const expressionSource = (wire: WireCandidate) => {
    if (!validExpressionIndex(wire.sourceIndexText, wire.sourceIndex)) return false;
    if (wire.relayGuid && (wrongRelays.has(wire.relayGuid) ||
        !relayOutput(wire.relaySourceIndexText, wire.relaySourceIndex))) return false;
    const owner = paramOwner(wire.sourceGuid);
    const source = owner?.obj ?? objectOwner(wire.sourceGuid);
    if (!source) return false;
    const outputs = pinListsFor(source).outputs;
    const slotOf = (param: GhParamInfo) => (param.element === source.element ? undefined : ghIndexedParam(param)) ?? outputs.indexOf(param);
    if (owner) return outputs.includes(owner.param) &&
      (wire.sourceIndex === undefined || wire.sourceIndex === slotOf(owner.param));
    if (wire.sourceIndex === undefined) return outputs.length <= 1;
    if (!outputs.length) return wire.sourceIndex === 0;
    return outputs.some(p => slotOf(p) === wire.sourceIndex);
  };
  const explicitNumericWires = new Map<GhObjectInfo, WireCandidate[]>();
  const isStandaloneNumeric = (component: string | undefined) =>
    component === GH_NUMBER_PARAM_GUID || component === GH_PANEL_GUID;
  for (const w of authoredWires) {
    if (!w.explicit) continue;
    const obj = objectOwner(w.targetGuid);
    const component = obj?.componentGuid.toLowerCase();
    if (!obj || (!isStandaloneNumeric(component) && component !== GH_EXPRESSION_GUID && component !== GH_EVALUATE_GUID)) continue;
    const rows = explicitNumericWires.get(obj) ?? [];
    rows.push(w);
    explicitNumericWires.set(obj, rows);
  }
  const stockLists = new Map<string, StockListArchive>();
  const circleCnrs = new Map<string, StockCircleCnrArchive>();
  const divideDomains2 = new Map<string, StockDivideDomain2>();
  const divideDomain2Sources = new Map<string, Record<string, string>>();
  const dispatches = new Map<string,{archive:NonNullable<ReturnType<typeof inspectStockDispatch>>;expected:Map<string,number>}>();
  const constructPlanes = new Map<string,{expected:Map<string,number>; missing:ReadonlySet<string>}>();
  const areaArchives = new Map<string,{expected:number; missing:boolean}>();
  const expressionArchives = new Map<string,{source:NonNullable<ReturnType<typeof inspectStockExpression>>;expected:Map<string,number>}>();
  const expressionChecks = new Map<string, { param: GhParamInfo; wires: WireCandidate[] }[]>();
  const resolvedExpressionWires = new Map<WireCandidate, string>();
  const domainAuthoredWires = new Map<GhObjectInfo, Array<Pick<WireCandidate, "sourceGuid" | "sourceIndex" | "targetGuid" | "targetIndex">>>();
  for (const {sourceGuid, sourceIndex, targetGuid, targetIndex} of authoredWires) {
    for (const owner of new Set([objectOwner(sourceGuid), objectOwner(targetGuid)])) {
      if (!owner || ![GH_RANGE_GUID, GH_PANEL_GUID, GH_CONSTRUCT_DOMAIN_GUID, GH_DECONSTRUCT_DOMAIN_GUID]
        .includes(owner.componentGuid.toLowerCase())) continue;
      const rows = domainAuthoredWires.get(owner) ?? [];
      rows.push({sourceGuid, sourceIndex, targetGuid, targetIndex});
      domainAuthoredWires.set(owner, rows);
    }
  }
  const domainTarget = (target: GhObjectInfo, wire: WireCandidate) =>
    nativeDomainPort(target.componentGuid.toLowerCase(), wire.targetParam ?? paramOwner(wire.targetGuid)?.param, wire.targetIndex);
  const domainInputWires = (obj: GhObjectInfo, pin: ReturnType<typeof nativeDomainPort>) =>
    (incoming.get(obj) ?? []).filter(wire => domainTarget(obj, wire) === pin);
  const sourceIdentity = (wire: WireCandidate) => {
    if (wire.relayGuid) return `${wire.relayGuid}/${wire.relaySourceIndex ?? 0}`;
    const owner = paramOwner(wire.sourceGuid);
    const output = owner ? pinListsFor(owner.obj).outputs.indexOf(owner.param) : -1;
    return `${owner?.obj.instanceGuid.toLowerCase() ?? wire.sourceGuid.toLowerCase()}/${output >= 0 ? output : wire.sourceIndex ?? 0}`;
  };
  const hasOneSource = (rows: WireCandidate[]) =>
    new Set(rows.map(sourceIdentity)).size === 1 &&
    rows.every(w => knownSources.has(cleanGuid(w.sourceGuid).toLowerCase()));
  const domainParam = (obj: GhObjectInfo, pin: ReturnType<typeof nativeDomainPort>) =>
    pinListsFor(obj).inputs.find(param => nativeDomainPort(obj.componentGuid.toLowerCase(), param) === pin);

  const domainPanels = new Map<GhObjectInfo, { start: number; end: number }>();
  const panelUses = new Map<GhObjectInfo, WireCandidate[]>();
  for (const wire of candidates) {
    const source = objectOwner(wire.sourceGuid);
    if (source?.componentGuid.toLowerCase() !== GH_PANEL_GUID) continue;
    const uses = panelUses.get(source) ?? [];
    uses.push(wire);
    panelUses.set(source, uses);
  }
  if (specByKind.has("math.construct_domain")) {
    for (const [panel, uses] of panelUses) {
      if (incoming.get(panel)?.length || (parseFirstNumber(panel.lookup.get("sourcecount")) ?? 0) !== 0 ||
          ghPersistentData(panel.element)) continue;
      const text = findItemElement(panel.element, ["UserText"], { skipParams: true, skipNestedObjects: true });
      const value = text && ghLiteralInterval(textContent(text), /[ \t]+to[ \t]+/i, true);
      if (value && uses.every(wire => {
        const target = objectOwner(wire.targetGuid);
        const remapPort = target?.componentGuid.toLowerCase() === GH_REMAP_GUID
          ? stockRemapPort(wire.targetParam ?? paramOwner(wire.targetGuid)?.param, wire.targetIndex, "Input") : undefined;
        const arcAngle=target?.componentGuid.toLowerCase()===GH_ARC_GUID&&
          stockArcPort(wire.targetParam??paramOwner(wire.targetGuid)?.param,wire.targetIndex,"Input")==="gh_arc_angle";
        return target && (domainTarget(target, wire) === "domain" || remapPort === "source_domain" ||
          remapPort === "target_domain" || arcAngle) &&
          (wire.sourceIndex === undefined || wire.sourceIndex === 0);
      })) domainPanels.set(panel, value);
    }
  }

  const domainConstructs = new Set(componentObjects.filter(obj =>
    obj.componentGuid.toLowerCase() === GH_CONSTRUCT_DOMAIN_GUID && specByKind.has("math.construct_domain") &&
    (["start", "end"] as const).every(pin => {
      const rows = domainInputWires(obj, pin);
      if (rows.length) return hasOneSource(rows) && rows.every(w => objectOwner(w.sourceGuid) !== obj);
      const param = domainParam(obj, pin);
      const tree = param && ghPersistentData(param.element);
      const text = param && paramScalarText(param);
      return (!tree || !ghDataHasMultipleValues(tree)) && (text === undefined || ghSingleNumber(text) !== undefined);
    })));
  const isDomainSource = (wire: WireCandidate) => {
    const source = objectOwner(wire.sourceGuid);
    return !!source && (domainPanels.has(source) || domainConstructs.has(source) &&
      nativeDomainOutput(GH_CONSTRUCT_DOMAIN_GUID, paramOwner(wire.sourceGuid)?.param ?? wire.sourceParam, wire.sourceIndex) === "domain");
  };

  // Literal-value resolver for wired params whose source is a baked
  // Grasshopper parameter (slider / number / vector / plane object).
  // Used by the transform port gate to tell whether a wired Axis or
  // Twist Start/End actually holds the catalog-compatible value.
  const upstreamLiterals: GhUpstreamLiteralResolver = {
    scalarOf(param) {
      for (const sourceGuid of param.sources) {
        const key = cleanGuid(sourceGuid).toLowerCase();
        const owner = paramOwnerByGuid.get(relayRoots.get(key)?.sourceGuid.toLowerCase() ?? key);
        if (!owner) continue;
        const text =
          getItemOrParam(owner.obj, ["Value", "Amount", "Current", "State"]) ??
          paramScalarText(owner.param);
        const value = parseFirstNumber(text);
        if (value !== undefined) return value;
      }
      return undefined;
    },
    vecOf(param) {
      for (const sourceGuid of param.sources) {
        const key = cleanGuid(sourceGuid).toLowerCase();
        const owner = paramOwnerByGuid.get(relayRoots.get(key)?.sourceGuid.toLowerCase() ?? key);
        if (!owner) continue;
        const v =
          vecFromObj(owner.obj, ["Value", "Vector", "Point", "Center", "Origin"]) ??
          vecFromObj(owner.obj, ["Plane", "PlaneOrigin"]);
        if (v) return v;
      }
      return undefined;
    },
  };

  const usedSurfaceParams = new Set(authoredWires.map(wire => objectOwner(wire.sourceGuid))
    .filter(source => source?.componentGuid.toLowerCase() === GH_SURFACE_PARAM_GUID));
  const terminalSurfaceInput = (obj: GhObjectInfo, rows: readonly WireCandidate[]) => {
    if (usedSurfaceParams.has(obj) || rows.length !== 1 ||
        parseBoolText(obj.lookup.get("hidden")) === true ||
        (parseFirstNumber(obj.lookup.get("sourcecount")) ?? 0) > 1 ||
        hasGhTreeModifiers(obj.items) ||
        ["flatten", "graft", "reverse", "simplify"].some(key => parseBoolText(obj.lookup.get(key)) === true)) return;
    const [wire] = rows;
    if (!validExpressionIndex(wire.targetIndexText, wire.targetIndex) ||
        (wire.targetIndex ?? 0) !== 0 || !expressionSource(wire)) return;
    const source = objectOwner(wire.sourceGuid);
    // Stock Sphere produces the verified native surface in this path.
    // Keeping the parameter opaque avoids guessing generic GH casts/relays.
    return source?.componentGuid.toLowerCase() === GH_SPHERE_GUID &&
      chooseKind(source, upstreamLiterals).kind === "solid.sphere" ? wire : undefined;
  };

  // Create nodes.
  const nodes: NodeInstance[] = [];
  const nodeIdByGuid = new Map<string, string>();
  const usedNodeIds = new Set<string>();
  const kindByNodeId = new Map<string, string>();
  const pinListsByNodeId = new Map<string, PinLists>();
  const unmappedPinsByNodeId = new Map<string, { inputs: Map<string, string>; outputs: Map<string, string> }>();
  let mappedCount = 0;
  let unmappedCount = 0;
  const booleanPanels = new Map<string, { values: boolean[]; consumers: boolean[]; label: string; warning?: number }>();
  const stockPlaneCurveInputs = new Map<string, string[]>();
  const authoredScalarSliders = new Set<string>();
  const exactStockPointSources = new Set<string>();
  const stockPointMakers = new Map<string, number>();
  const stockRotates = new Map<string,{archive:NonNullable<ReturnType<typeof inspectStockRotate3D>>; counts:Map<string,number>; modified:boolean}>();
  const stockDeconstructs = new Map<string, { complete: boolean; missing: boolean; expected: number; literal?: PinValue }>();
  const stockBooleans = new Map<string, {
    archive: NonNullable<ReturnType<typeof inspectStockBoolean>>;
    expected: number;
  }>();
  const stockPointRelays = new Map<string, { expected: number; missing: boolean }>();
  const stockNegative = new Map<string, { complete: boolean; missing: boolean; count: number; literal?: PinValue }>();
  const stockArcImports = new Map<string, { archived: boolean; required: Map<string,number>; missing: string[] }>();
  const stockRemapWires = new Map<string, readonly string[]>();
  const stockPanelSources = new Map<string, {declared:number; missing:string[]}>();
  const stockPanelWarnings = new Map<string,string>();
  const numberLiterals = new Map<string, {
    values: number[];
    consumers: (GhNumberConsumer | undefined)[];
    panelLabel?: string;
    warning?: number;
  }>();

  const hasLiveInput = (
    obj: GhObjectInfo, matches: (param: GhParamInfo | undefined, index?: number) => boolean,
  ) => (incoming.get(obj) ?? []).some(wire => {
    const source = wire.sourceGuid.toLowerCase();
    const owner = paramOwnerByGuid.get(wire.targetGuid.toLowerCase());
    return knownSources.has(source) && (paramOwnerByGuid.get(source)?.obj ?? objectByGuid.get(source)) !== obj &&
      matches(wire.targetParam ?? owner?.param, wire.targetIndex);
  });

  for (const obj of componentObjects) {
    if (relayRoots.has(obj.instanceGuid.toLowerCase())) continue;
    let selected = chooseKind(obj, upstreamLiterals);
    const component = obj.componentGuid.toLowerCase();
    const numberArchive = component === GH_NUMBER_PARAM_GUID ? ghPersistentData(obj.element) : undefined;
    const numberTreeMarkers = numberArchive ? ghNumberTreeMarkers(obj.element) : [];
    const marker = numberTreeMarkers[0]?.trim() ?? obj.lookup.get("tomo3dnumbertree");
    // Repeated identical version records don't change the interpretation.
    // Conflicting versions keep every raw record without activating one.
    const nativeNumberTree = numberArchive && numberTreeMarkers.every(s => s.trim() === marker) &&
      !incoming.get(obj)?.length && specByKind.has("input.float_tree")
      ? ghLiteralNumberTree(obj, numberArchive, marker) : undefined;
    if (nativeNumberTree) selected = {kind:"input.float_tree",mapped:true};
    const sourceRows = incoming.get(obj) ?? [];
    if (component === GH_LIST_ITEM_GUID) {
      const legacy = specByKind.get("list.get_float");
      const values = legacy?.inputs.find(pin => pin.id === "values");
      // Keep legacy scalar execution when its original FloatList connection
      // is compatible. Stock trees and generic point producers are not floats.
      const listItemTarget = (wire: WireCandidate) => wire.targetParam ?? paramOwner(wire.targetGuid)?.param;
      const requiresArchivalPorts = sourceRows.some(wire => {
        const target = listItemTarget(wire);
        return (target ? listItemPin(target.element, 0, "in") : wire.targetIndex === 2 ? "wrap" : "") === "wrap";
      }) || pinListsFor(obj).outputs.length > 1;
      const hasLegacyFloatList = !requiresArchivalPorts && values && sourceRows.some(wire => {
        const target = wire.targetParam ?? paramOwner(wire.targetGuid)?.param;
        if (target ? ghIndexedParam(target) !== 0 : (wire.targetIndex ?? 0) !== 0) return false;
        const producer = objectOwner(wire.sourceGuid);
        if (!producer || producer === obj) return false;
        if (producer.componentGuid.toLowerCase() === GH_NUMBER_PARAM_GUID && !incoming.get(producer)?.length) {
          const archive = ghPersistentData(producer.element);
          if (archive && !ghNumberTreeMarkers(producer.element).length &&
              !producer.lookup.has("tomo3dnumbertree") && ghLiteralNumberValues(producer,archive)?.length) return true;
        }
        const source = wire.sourceParam ?? paramOwner(wire.sourceGuid)?.param;
        const outputs = specByKind.get(chooseKind(producer,upstreamLiterals).kind)?.outputs
          .filter(pin => pin.pin_type !== "Exec") ?? [];
        const output = (source && matchPinByParam(outputs,source)) ??
          outputs[wire.sourceIndex ?? -1] ?? (outputs.length === 1 ? outputs[0] : undefined);
        return output?.pin_type === "FloatList";
      });
      if (!hasLegacyFloatList) selected = { kind: GH_UNMAPPED_KIND, mapped: false,
        reason: "Stock List Item ports and authored data are preserved without substituting a scalar for a generic list" };
    }
    const remapParams: Record<string,PinValue> = {};
    const requiredRemapWires: string[] = [];
    if (component === GH_REMAP_GUID) {
      const ports = pinListsFor(obj).inputs;
      const remapWires = (name: string) => sourceRows.filter(w =>
        stockRemapPort(w.targetParam ?? paramOwner(w.targetGuid)?.param, w.targetIndex, "Input") === name);
      const canMap = ["value", ...REMAP_DOMAINS].every(name => {
        const param = ports.find(p=>stockRemapPort(p, undefined, "Input") === name);
        if (param && (hasGhTreeModifiers(param.items) ||
            ghArchiveEntries(param.element).some(field=>ghArchiveLabel(field)==="internalexpression"))) return false;
        const literal = stockRemapLiteral(param, name !== "value");
        if (literal) remapParams[name]=literal;
        const rows = remapWires(name);
        if (!rows.length) return !!literal;
        if (!hasOneSource(rows)) return false;
        requiredRemapWires.push(name);
        if (name!=="value") return rows.every(isDomainSource);
        return rows.every(w => {
          const producer=objectOwner(w.sourceGuid);
          if (!producer || producer===obj) return false;
          if (producer.componentGuid.toLowerCase()===GH_NUMBER_PARAM_GUID && !incoming.get(producer)?.length) {
            const archive=ghPersistentData(producer.element);
            return !!archive && ghLiteralNumberValues(producer, archive)?.length===1 && !ghNumberTreeMarkers(producer.element).length;
          }
          const known=specByKind.get(chooseKind(producer,upstreamLiterals).kind)?.outputs.filter(pin=>pin.pin_type!=="Exec")??[];
          const source=w.sourceParam??paramOwner(w.sourceGuid)?.param;
          const trig=GH_TRIG_OUTPUT.get(producer.componentGuid.toLowerCase());
          if (trig) return (source ? pinListsFor(producer).outputs.indexOf(source) : w.sourceIndex??0) === 0;
          const pin=(source&&matchPinByParam(known,source))??known[w.sourceIndex??-1]??(known.length===1?known[0]:undefined);
          return pin?.pin_type==="Float"||pin?.pin_type==="Int";
        });
      });
      selected=canMap ? {kind:"math.remap",mapped:true} :
        {kind:GH_UNMAPPED_KIND,mapped:false,reason:"Stock Remap Numbers needs one numeric value and two typed domains; the original ports were kept"};
    }
    const terminalSurface = component === GH_SURFACE_PARAM_GUID ? terminalSurfaceInput(obj, sourceRows) : undefined;
    const pointPort = (candidate: WireCandidate) => stockPointPort(component,
      candidate.targetParam ?? paramOwner(candidate.targetGuid)?.param, candidate.targetIndex, "Input");
    const inputRows = (pin: string) => sourceRows.filter(candidate => pointPort(candidate) === pin);
    const movedPoints = component === GH_MOVE_GUID && inputRows("points").some(wire => {
      const source = objectOwner(wire.sourceGuid);
      const output = paramOwner(wire.sourceGuid)?.param;
      return source?.componentGuid.toLowerCase() === GH_CULL_PATTERN_GUID &&
        nativeCullPort(output, wire.sourceIndex, "Output") === "points";
    });
    const liveCurve = component === GH_CURVE_PARAM_GUID && (sourceRows.length > 0 ||
      (parseFirstNumber(obj.lookup.get("sourcecount")) ?? 0) > 0);
    const stockWeave = component === GH_WEAVE_GUID;
    const listPorts = pinListsFor(obj);
    const changesPorts = obj.params.some(param => hasGhTreeModifiers(param.items) ||
      parseBoolText(itemLookup(param.items).get("reverse")) === true);
    const motion = movedPoints && listPorts.inputs.find(param => stockPointPort(component,param,undefined,"Input") === "offset");
    const motionTree = motion ? ghPersistentData(motion.element) : undefined;
    const motionLiteral = motionTree && ghStoredMoveOffset(motionTree);
    const motionWired = movedPoints && inputRows("offset").length > 0;
    const pattern = stockWeave && listPorts.inputs.find(param => stockPointPort(component,param,undefined,"Input") === "pattern");
    const patternTree = pattern ? ghPersistentData(pattern.element) : undefined;
    const weavePattern = patternTree && ghStoredWeavePattern(patternTree);
    const listAddresses = (movedPoints || stockWeave) && sourceRows.every(wire => {
      if (!validExpressionIndex(wire.targetIndexText,wire.targetIndex) || pointPort(wire) === undefined || !expressionSource(wire)) return false;
      const sourceComponent = objectOwner(wire.sourceGuid)?.componentGuid.toLowerCase();
      return (sourceComponent !== GH_MOVE_GUID && sourceComponent !== GH_WEAVE_GUID) ||
        stockPointPort(sourceComponent,paramOwner(wire.sourceGuid)?.param,wire.sourceIndex,"Output") === "points";
    });
    if (movedPoints && !changesPorts && listAddresses && inputRows("points").length === 1 &&
        inputRows("offset").length <= 1 && (motionWired || motionLiteral) && specByKind.has("list.move_points")) {
      selected = {kind:"list.move_points",mapped:true};
    } else if (stockWeave && !changesPorts && listAddresses && inputRows("pattern").length === 0 &&
               inputRows("list_a").length === 1 && inputRows("list_b").length === 1 &&
               listPorts.inputs.length === 3 && weavePattern &&
               parseBoolText(obj.lookup.get("nullgaps")) !== true) {
      selected = {kind:"list.weave",mapped:true};
    } else if (movedPoints || stockWeave || liveCurve) {
      selected = {kind:GH_UNMAPPED_KIND,mapped:false,
        reason: liveCurve ? "Grasshopper Curve parameter's live source was kept; no inactive empty curve was substituted"
          : "Grasshopper point Move/Weave has a source, pattern or stream outside the flat typed lane; all authored addresses were kept"};
    }
    const expressionObject = component === GH_EXPRESSION_GUID || component === GH_EVALUATE_GUID;
    const archiveExpression = expressionObject ? inspectStockExpression(obj.element) : undefined;
    const literalElement = component === GH_EXPRESSION_GUID
      ? findItemElement(obj.element, ["Expression"], {skipParams: true, skipNestedObjects: true})
      : undefined;
    const expressionLiteral = archiveExpression?.formula ?? (literalElement && textContent(literalElement));
    const expressionWires = expressionObject ? incoming.get(obj) ?? [] : [];
    const wiresFor = (p: GhParamInfo) => expressionWires.filter(w => expressionTarget(obj, w) === p);
    const formula = component === GH_EVALUATE_GUID ? pinListsFor(obj).inputs.find(p=>ghIndexedParam(p)===0) : undefined;
    const formulaOccupied = !!formula && expressionWires.some(w=>!expressionTarget(obj,w)||expressionTarget(obj,w)===formula);
    const staticText = component === GH_EVALUATE_GUID
      ? archiveExpression && formula ? stockStaticFormula(archiveExpression,formulaOccupied) : undefined : expressionLiteral;
    const offset = component === GH_EVALUATE_GUID ? 1 : 0;
    const plan = expressionObject && specByKind.has(SCALAR_EXPRESSION)
      ? ghScalarExpression(obj, staticText, p => wiresFor(p).length > 0,offset) : undefined;
    const scalarExpression = plan && !plan.used.some(p=>archiveExpression?.missing.has(`v${ghIndexedParam(p)!-offset}`)) ? plan : undefined;
    if (scalarExpression) selected = {kind: SCALAR_EXPRESSION, mapped: true};
    else if (expressionObject) selected = {kind: GH_UNMAPPED_KIND, mapped: false,
      reason: "Only stock scalar arithmetic with up to two variable ports is evaluated; the original expression and sockets were kept"};
    const panelDomain = domainPanels.get(obj);
    if (panelDomain) selected = { kind: "math.construct_domain", mapped: true };
    const nativeReverse = component === GH_REVERSE_LIST_GUID && selected.kind === "list.reverse_float";
    const reverseParam = nativeReverse ? pinListsFor(obj).inputs.find(param => nativeReverseListPort(param, undefined, "Input")) : undefined;
    const reverseTree = reverseParam && ghPersistentData(reverseParam.element);
    const reverseWired = nativeReverse && hasLiveInput(obj, (param, index) => nativeReverseListPort(param, index, "Input"));
    const reverseDataMapping = nativeReverse && obj.params.some(param =>
      nativeReverseListPort(param, undefined, param.direction ?? "Input") &&
      (hasGhTreeModifiers(param.items) || parseBoolText(itemLookup(param.items).get("reverse")) === true));
    const reverseValues = reverseParam && reverseTree && !reverseWired && !hasGhTreeModifiers(reverseParam.items)
      ? ghLiteralNumberValues(obj, reverseTree) : undefined;
    const nativeDivide = component === GH_DIVIDE_CURVE_GUID && selected.kind === "list.curve_divide";
    const divideInput = nativeDivide ? pinListsFor(obj).inputs : [];
    const divideKinks = divideInput.find(param => nativeDividePort(param, undefined, "Input") === "gh_divide_kinks");
    const divideKinksTree = divideKinks && ghPersistentData(divideKinks.element);
    const divideKinksRaw = divideKinks && paramScalarText(divideKinks);
    const divideKinksValue = parseBoolText(divideKinksRaw);
    const divideKinksWired = nativeDivide && hasLiveInput(obj, (param, index) =>
      nativeDividePort(param, index, "Input") === "gh_divide_kinks");
    const divideCount = divideInput.find(param => nativeDividePort(param, undefined, "Input") === "count");
    const divideCountTree = divideCount && ghPersistentData(divideCount.element);
    const divideCountRaw = divideCount && paramScalarText(divideCount);
    const divideCountValue = ghSingleNumber(divideCountRaw);
    const divideCountWired = nativeDivide && hasLiveInput(obj, (param, index) =>
      nativeDividePort(param, index, "Input") === "count");
    const divideUnsupported = nativeDivide && (
      divideInput.some(param => hasGhTreeModifiers(param.items)) ||
      (!divideCountWired && divideCountTree &&
        (ghDataHasMultipleValues(divideCountTree) || !Number.isSafeInteger(divideCountValue))) ||
      (!divideKinksWired && divideKinksTree && (ghDataHasMultipleValues(divideKinksTree) || divideKinksValue === undefined))
    );
    const nativeCull = component === GH_CULL_PATTERN_GUID && selected.kind === "list.cull_bool_points";
    const cullPattern = nativeCull ? pinListsFor(obj).inputs.find(param => nativeCullPort(param, undefined, "Input") === "pattern") : undefined;
    const cullStored = cullPattern && ghPersistentData(cullPattern.element);
    const cullMask = cullStored && ghStoredCullMask(cullStored);
    const cullWired = nativeCull && hasLiveInput(obj, (param, index) => nativeCullPort(param, index, "Input") === "pattern");
    const cullSockets = sourceRows.map(wire => {
      const target = wire.targetParam ?? paramOwner(wire.targetGuid)?.param;
      const slot = nativeCullPort(target,wire.targetIndex,"Input");
      const ordinal = slot === "points" ? 0 : slot === "pattern" ? 1 : undefined;
      return validExpressionIndex(wire.targetIndexText,wire.targetIndex) &&
        (wire.targetIndex === undefined || wire.targetIndex === ordinal) &&
        expressionSource(wire) ? slot : undefined;
    });
    // One inline and one archive description can name the same wire.
    // Normalize validated endpoints, but never merge two records from the
    // same representation, different ports, or different relay paths.
    const cullSourceAddress = (wire: WireCandidate) => {
      const owner = paramOwner(wire.sourceGuid);
      const source = owner?.obj ?? objectOwner(wire.sourceGuid);
      if (!source) return;
      const outputs = pinListsFor(source).outputs;
      const matching = owner ? [owner.param] : wire.sourceIndex === undefined ? outputs
        : outputs.filter((p, i) => ((p.element === source.element ? undefined : ghIndexedParam(p)) ?? i) === wire.sourceIndex);
      if (outputs.length && matching.length !== 1) return;
      return JSON.stringify([source.instanceGuid.toLowerCase(), matching.length ? outputs.indexOf(matching[0]) : 0, wire.relayGuid ?? ""]);
    };
    const cullSeen = new Map<string, { wire: WireCandidate; paired: boolean }>();
    const cullConflict = nativeCull && sourceRows.some((wire, index) => {
      const pin = cullSockets[index];
      if (!pin) return true;
      const earlier = cullSeen.get(pin);
      if (!earlier) {
        cullSeen.set(pin, { wire, paired: false });
        return false;
      }
      if (earlier.paired || (earlier.wire.explicit === true) === (wire.explicit === true)) return true;
      const address = cullSourceAddress(wire);
      if (!address || cullSourceAddress(earlier.wire) !== address) return true;
      earlier.paired = true;
      return false;
    });
    const cullUnsupported = nativeCull && (cullConflict || obj.params.some(param =>
      hasGhTreeModifiers(param.items) || parseBoolText(itemLookup(param.items).get("reverse")) === true ||
      (parseFirstNumber(itemLookup(param.items).get("sourcecount")) ?? 0) > param.sources.length) ||
      (cullStored && !cullMask && !cullWired));
    const nativeSphere = selected.kind === "solid.sphere" && component === GH_SPHERE_GUID;
    const liveBase = nativeSphere && hasLiveInput(obj, (param, index) => nativeSphereInput(param, index) === "center");
    const base = nativeSphere ? pinListsFor(obj).inputs.find(param => nativeSphereInput(param) === "center") : undefined;
    const baseTree = base && ghPersistentData(base.element);
    const multiBase = baseTree && ghDataHasMultipleValues(baseTree) ? baseTree : undefined;

    const unitAxis = GH_UNIT_VECTOR_AXES.get(component);
    const factor = unitAxis ? pinListsFor(obj).inputs.find(param => nativeUnitVectorFactor(param)) : undefined;
    const factorTree = factor && ghPersistentData(factor.element);
    const factorRaw = factor && paramScalarText(factor);
    const factorValue = ghSingleNumber(factorRaw);
    const multiFactor = !!factorTree && ghDataHasMultipleValues(factorTree);
    const unsupportedFactor = unitAxis && !hasLiveInput(obj, nativeUnitVectorFactor) &&
      (multiFactor || ((factorTree || factorRaw !== undefined) && factorValue === undefined));
    const transformPorts = TRANSFORM_TARGET_PINS[selected.kind];
    const unmappedNumberInput = transformPorts && (incoming.get(obj) ?? []).some(wire => {
      const source = wire.sourceGuid.toLowerCase();
      const producer = paramOwnerByGuid.get(source)?.obj ?? objectByGuid.get(source);
      if (producer?.componentGuid.toLowerCase() !== GH_NUMBER_PARAM_GUID) return false;
      const param = wire.targetParam ?? paramOwnerByGuid.get(wire.targetGuid.toLowerCase())?.param ??
        (wire.targetIndex === undefined ? undefined : pinListsFor(obj).inputs[wire.targetIndex]);
      return param && [normKey(param.name), normKey(param.nickName)].some(name => transformPorts[name] === null);
    });
    const hasRangeDomain = component === GH_RANGE_GUID && selected.kind === "list.range";
    const domainWires = hasRangeDomain || component === GH_DECONSTRUCT_DOMAIN_GUID ? domainInputWires(obj, "domain") : [];
    const activeDomain = hasOneSource(domainWires) && domainWires.every(isDomainSource);
    const rangeStepsWires = hasRangeDomain ? domainInputWires(obj, "steps") : [];
    const liveRange = hasRangeDomain && activeDomain && specByKind.has("list.domain_range") &&
      (!rangeStepsWires.length || hasOneSource(rangeStepsWires));
    if (liveRange) selected = { kind: "list.domain_range", mapped: true };
    const deconstructParam = component === GH_DECONSTRUCT_DOMAIN_GUID ? domainParam(obj, "domain") : undefined;
    const deconstructTree = deconstructParam && ghPersistentData(deconstructParam.element);
    const literalDeconstruct = deconstructParam && !domainWires.length && (!deconstructTree || !ghDataHasMultipleValues(deconstructTree))
      ? ghLiteralInterval(paramScalarText(deconstructParam), /[ \t]*,[ \t]*/) : undefined;
    const stockArc = component===GH_ARC_GUID;
    const stockCircle = component===GH_CIRCLE_PLANE_GUID;
    const circleCnr = component === GH_CIRCLE_CNR_GUID ? inspectStockCircleCnr(obj.element) : undefined;
    const linkedCnrNormal = circleCnr && (incoming.get(obj) ?? []).some(w => {
      const param = w.targetParam ?? paramOwner(w.targetGuid)?.param;
      return (param ? ghIndexedParam(param) ?? pinListsFor(obj).inputs.indexOf(param) : w.targetIndex ?? 0) === 1;
    });
    const opaqueCnr = circleCnr && (linkedCnrNormal || !stockCircleCnrHasFixedXy(circleCnr) ||
      !specByKind.has("curve.circle")) ? circleCnr : undefined;
    if (circleCnr && !opaqueCnr) selected = {kind:"curve.circle",mapped:true};
    const planeCurve=stockArc||stockCircle;
    const slots = stockArc ? ["plane","radius","gh_arc_angle"] : ["plane","radius"];
    const planeCurvePort = (slot:string) => planeCurve ? pinListsFor(obj).inputs.find(p=>stockArcPort(p,undefined,"Input")===slot) : undefined;
    const angleParam=stockArc ? planeCurvePort("gh_arc_angle") : undefined;
    const planeParam=planeCurvePort("plane"), radiusParam=planeCurvePort("radius");
    const storedPlane=stockTypedPlane(planeParam), arcAngle=stockRemapLiteral(angleParam,true);
    const storedRadius=stockRemapLiteral(radiusParam,false);
    const planeCurveRows=(slot:string)=>planeCurve ? (incoming.get(obj)??[]).filter(w=>
      stockArcPort(w.targetParam??paramOwner(w.targetGuid)?.param,w.targetIndex,"Input")===slot) : [];
    const authoredPlaneCurveInputs: string[]=[];
    const unknownPlaneCurveInput = planeCurve && slots.some(slot=>{
      const p=planeCurvePort(slot), rows=planeCurveRows(slot);
      if(!p) return true;
      if(hasGhTreeModifiers(p.items)) return true;
      const expected=parseFirstNumber(itemLookup(p.items).get("sourcecount"))??0;
      if(rows.length||expected) {
        authoredPlaneCurveInputs.push(slot);
        return !hasOneSource(rows) || expected>new Set(rows.map(sourceIdentity)).size;
      }
      const value=slot==="plane"?storedPlane:slot==="radius"?storedRadius:arcAngle;
      return !value&&!!ghPersistentData(p.element);
    });
    const archivedArc = stockArc && obj.lookup.get(STOCK_ARC_ARCHIVE_MARKER.toLowerCase()) === "1";
    const stockPoint = component === GH_STOCK_POINT_GUID ? inspectStockPoint(obj.element) : undefined;
    const pointRows = stockPoint ? incoming.get(obj) ?? [] : [];
    const pointCount = stockPoint ? Math.max(stockPoint.declared, stockPoint.sources.length, new Set(pointRows.map(sourceIdentity)).size) : 0;
    const pointValue = stockPoint && !pointCount && !stockPoint.missing && !hasGhTreeModifiers(obj.items)
      && specByKind.has("input.vec3") ? stockPoint.stored?.point : undefined;
    if (pointValue) selected = {kind:"input.vec3",mapped:true};
    const rotate3d = component === GH_ROTATE3D_GUID ? inspectStockRotate3D(obj.element) : undefined;
    const deconstructPoint = component === GH_DECONSTRUCT_POINT_GUID ? inspectStockDeconstructPoint(obj.element) : undefined;
    const negative = component === GH_NEGATIVE_GUID;
    const dispatch = component === GH_DISPATCH_GUID ? inspectStockDispatch(obj.element) : undefined;
    const constructPlane = component === GH_CONSTRUCT_PLANE_GUID ? inspectStockConstructPlane(obj.element) : undefined;
    const area = component === GH_AREA_GUID ? inspectStockArea(obj.element) : undefined;
    const stockList = component === GH_SHORTEST_LIST_GUID || component === GH_REPEAT_DATA_GUID ||
      component === GH_STOCK_VECTOR_GUID || component === GH_DIVIDE_CURVE_GUID ? inspectStockListArchive(obj.element) : undefined;
    const stockVector = stockList?.flavor === "vector";
    const refusal = stockList && !stockVector && stockList.flavor !== "divide"
      ? "The authored list component is preserved without native evaluation"
      : opaqueCnr ? "Circle CNR preserves its authored Center, Normal and Radius without substituting an XY circle"
      : component === GH_DISPATCH_GUID ? "Dispatch preserves the authored list, Boolean pattern and both outputs"
      : component === GH_CONSTRUCT_PLANE_GUID ? "Construct Plane retains the authored Point and both axes without substituting a normal-only plane"
      : component === GH_AREA_GUID ? "Stock Area geometry and centroid are preserved without substituting XY section properties"
      : stockPoint && !pointValue
      ? "The original Point parameter has live, empty or non-scalar data; no point was substituted"
      : rotate3d ? "Rotate 3D is preserved until its live scalar inputs and output semantics are resolved"
      : deconstructPoint ? "Deconstruct Point is preserved until its scalar Point source is resolved"
      : negative ? "Negative is preserved until its scalar source is resolved"
      : unknownPlaneCurveInput ? `The stock ${stockArc?"Arc":"Circle"} has an unresolved or branched input; no default curve was substituted`
      : hasRangeDomain && domainWires.length && !liveRange
      ? "The connected Grasshopper Range inputs were kept instead of using the inactive default; the Domain or Steps source is not one supported value"
      : component === GH_CONSTRUCT_DOMAIN_GUID && !domainConstructs.has(obj)
      ? "The Grasshopper Construct Domain endpoints are not two scalar values; the authored data were kept"
      : component === GH_DECONSTRUCT_DOMAIN_GUID && !activeDomain && !literalDeconstruct
      ? "The Grasshopper interval source was kept; it does not provide one supported Domain"
      : unmappedNumberInput
      ? "The connected Number input has no native transform port. The original connection was kept"
      : multiBase && !liveBase
      ? "Multiple Grasshopper Sphere Base values are not yet supported for exact preview or Bake. Original branches were kept; no single sphere was substituted"
      : cullUnsupported
      ? "The Grasshopper Cull Pattern has a transformed port or unresolved stored branch; the original data were kept"
      : divideUnsupported
      ? "The Grasshopper Divide Curve has branched or unresolved authored input; the original data were kept"
      : reverseDataMapping || (reverseTree && !reverseWired && !reverseValues)
      ? "The Grasshopper Reverse List has a port transformation or stored data outside one numeric branch; the original data were kept"
      : unsupportedFactor
        ? `Grasshopper ${readableGhLabel(obj)} requires one numeric Factor for exact evaluation. The authored values were kept`
        : selected.kind === "nurbs.loft"
          ? nativeLoftUnsupported(obj, incoming, objectByGuid, paramOwnerByGuid, specByKind, upstreamLiterals)
          : undefined;
    const { kind, mapped, reason } = refusal
      ? {kind: GH_UNMAPPED_KIND, mapped: false, reason: refusal} : selected;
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
    const domainKind = kind === "math.construct_domain" || kind === "math.deconstruct_domain" || kind === "list.domain_range";
    const opaquePersistence = !mapped && !expressionObject && !stockVector &&
      component !== GH_NUMBER_PARAM_GUID && component !== GH_PANEL_GUID ? ghOpaqueParameterData(obj.element) : undefined;
    const params: Record<string, PinValue> = mapped
      ? pointValue ? stockPointParams(pointValue) : unitAxis || domainKind ? {} : buildMappedParams(obj, kind, spec)
      : stockVector || component === GH_DIVIDE_DOMAIN2_GUID ? {} : buildUnmappedParams(obj, !!opaquePersistence || component === GH_TEXT_PARAM_GUID);
    if (component === GH_STOCK_BOOLEAN_GUID) {
      const archive = inspectStockBoolean(obj.element);
      if (archive) {
        const expected = Math.max(archive.declared, new Set((incoming.get(obj) ?? []).map(sourceIdentity)).size);
        stockBooleans.set(nodeId, {archive,expected});
        params.gh_stock_boolean_original = sv(JSON.stringify(obj.element));
      }
    }
    if (kind === "input.bool_toggle" && !obj.params.some(param=>param.direction==="Input") &&
        normKey(obj.name) === "booleantoggle") {
      const raw = sv(JSON.stringify(obj.element));
      const authored = readBooleanToggleArchive(raw)?.value;
      if (authored !== undefined) params.value = bv(authored);
      params.gh_stock_boolean_toggle_original = raw;
    }
    if (stockList) {
      if (!mapped) stockLists.set(nodeId, stockList);
      params.gh_stock_list_original = sv(JSON.stringify(obj.element));
    }
    if (component === GH_DIVIDE_DOMAIN2_GUID) {
      const archive = inspectStockDivideDomain2(obj.element);
      if (archive) {
        divideDomains2.set(nodeId, archive);
        params.gh_stock_divide_domain2_original = sv(JSON.stringify(obj.element));
      }
    }
    if (circleCnr) circleCnrs.set(nodeId, circleCnr);
    if (opaqueCnr) params.gh_stock_circle_cnr_original = sv(JSON.stringify(obj.element));
    if (dispatch) {
      const inputs=pinListsFor(obj).inputs, rows=incoming.get(obj)??[];
      const expected=new Map([...dispatch.inputsState].map(([pin,p])=>[pin,p.expected]));
      for(const [i,p] of inputs.entries()){
        const slot=ghIndexedParam(p)??i, pin=stockDispatchPin(slot,"in");
        const current = new Set(rows.filter(w=>{
          const target=w.targetParam??paramOwner(w.targetGuid)?.param;
          return (target?ghIndexedParam(target)??inputs.indexOf(target):w.targetIndex??0)===slot;
        }).map(sourceIdentity)).size;
        expected.set(pin,Math.max(expected.get(pin)??0,current));
      }
      dispatches.set(nodeId,{archive:dispatch,expected});
      params.gh_stock_dispatch_original=sv(JSON.stringify(obj.element));
    }
    if (constructPlane) {
      const inputs = pinListsFor(obj).inputs, rows = incoming.get(obj) ?? [];
      const expected = new Map(constructPlane.expectedSources);
      for (const [i,p] of inputs.entries()) {
        const slot = ghIndexedParam(p) ?? i;
        const pin = constructPlanePin(slot,"in");
        const current = new Set(rows.filter(w => {
          const target = w.targetParam ?? paramOwner(w.targetGuid)?.param;
          return (target ? ghIndexedParam(target) ?? inputs.indexOf(target) : w.targetIndex ?? 0) === slot;
        }).map(sourceIdentity)).size;
        expected.set(pin,Math.max(expected.get(pin) ?? 0,current));
      }
      constructPlanes.set(nodeId,{expected,missing:constructPlane.missing});
      params.gh_stock_construct_plane_original = sv(JSON.stringify(obj.element));
    }
    if (area) {
      const rows = incoming.get(obj) ?? [];
      areaArchives.set(nodeId, {
        expected: Math.max(area.expected, area.sources.length, new Set(rows.map(sourceIdentity)).size),
        missing: area.missing,
      });
      params.gh_stock_area_original = sv(JSON.stringify(obj.element));
    }
    if (pointValue) exactStockPointSources.add(nodeId);
    if (kind === "math.make_vec3" && component === "3581f42a-9592-4549-bd6b-1c0fc39d067b") {
      const inputs = pinListsFor(obj).inputs;
      const rows = incoming.get(obj) ?? [];
      const expected = new Set(rows.map(sourceIdentity)).size;
      const authored = inputs.reduce((count,p) => count + (parseFirstNumber(itemLookup(p.items).get("sourcecount")) ?? 0),0);
      if (expected >= authored && inputs.length === 3 && inputs.every(p => !hasGhTreeModifiers(p.items) &&
        (!ghPersistentData(p.element) || isNegativeScalar(stockRemapLiteral(p,false)))))
        stockPointMakers.set(nodeId,expected);
    }
    if (rotate3d) {
      const lists=pinListsFor(obj);
      const rows=incoming.get(obj)??[];
      const counts=new Map<string,number>();
      for (const [i,p] of lists.inputs.entries()) {
        const pin=rotate3dPin(ghIndexedParam(p)??i,"in");
        const stored=parseFirstNumber(itemLookup(p.items).get("sourcecount"))??0;
        const actual=new Set(rows.filter(w=>{
          const target=w.targetParam??paramOwner(w.targetGuid)?.param;
          return target? (ghIndexedParam(target)??lists.inputs.indexOf(target))===(ghIndexedParam(p)??i)
            : (w.targetIndex??0)===(ghIndexedParam(p)??i);
        }).map(sourceIdentity)).size;
        counts.set(pin,Math.max(stored,actual));
      }
      const modified=[...lists.inputs,...lists.outputs].some(p=>{
        const items=collectItems(p.element,{skipParams:true,skipNestedObjects:true,skipPersistentData:true});
        const lookup=itemLookup(items);
        return hasGhTreeModifiers(items)||["reverse","simplify"].some(k=>parseBoolText(lookup.get(k))===true);
      });
      stockRotates.set(nodeId,{archive:rotate3d,counts,modified});
      params.gh_stock_rotate3d_original=sv(JSON.stringify(obj.element));
    }
    if (deconstructPoint) {
      const rows = incoming.get(obj) ?? [];
      const expected = Math.max(deconstructPoint.declared,deconstructPoint.sources.length,new Set(rows.map(sourceIdentity)).size);
      const p = pinListsFor(obj).inputs[0];
      stockDeconstructs.set(nodeId, {
        // Dormant branch paths and active socket mapping are different.
        // A real singleton wire can replace an archived, non-scalar literal.
        complete: deconstructPoint.canonical && !!p && !hasGhTreeModifiers(collectItems(p.element, {
          skipParams:true,skipNestedObjects:true,skipPersistentData:true,
        })) && pinListsFor(obj).outputs.every(p => !hasGhTreeModifiers(p.items)),
        missing: deconstructPoint.missing,
        expected,
        literal: deconstructPoint.literal ? {kind:"Vec3",value:deconstructPoint.literal} : undefined,
      });
      params.gh_stock_deconstruct_point_original = sv(JSON.stringify(obj.element));
    }
    if (stockPoint && (!pointValue || stockPointNeedsArchive(stockPoint))) {
      params.gh_stock_point_original = sv(JSON.stringify(obj.element));
      if (!pointValue) stockPointRelays.set(nodeId, {expected:pointCount,missing:stockPoint.missing});
    }
    if (negative) {
      const { inputs, outputs } = pinListsFor(obj);
      const input = inputs[0], output = outputs[0];
      const rows = incoming.get(obj) ?? [];
      const count = new Set(rows.map(sourceIdentity)).size;
      const lookup = input && itemLookup(input.items);
      const declared = lookup ? parseFirstNumber(lookup.get("sourcecount")) ?? 0 : 0;
      const gap = declared > count || (rows.length > 0 && !rows.every(w => knownSources.has(cleanGuid(w.sourceGuid).toLowerCase())));
      const savedMissing = obj.lookup.get(MISSING_NEGATIVE_INPUT.toLowerCase());
      const currentSources = (input ? expressionEmbeddedSources(input) : []).map(w => w.sourceGuid.toLowerCase()).sort();
      const missing = gap || savedMissing === JSON.stringify(currentSources);
      const persistent = input && ghPersistentData(input.element);
      const leaves = persistent && ghFlatLeaves(persistent);
      const datum = leaves?.length === 1 ? leaves[0] : undefined;
      const code = datum && getAttrCI(datum, ["type_code", "type"]);
      const value = datum && !datum.children.length && ghArchiveLabel(datum) === "number"
        ? ghSingleNumber(textContent(datum)) : undefined;
      const literal = value === undefined ? undefined : code === "6" || code === "5" ? fv(value) :
        (code === "3" || code === "4") && Number.isSafeInteger(value) ? iv(value) : undefined;
      const complete = !!input && !!output && inputs.length === 1 && outputs.length === 1 &&
        [input, output].every(p => !hasGhTreeModifiers(p.items)) &&
        (!persistent || isNegativeScalar(literal));
      stockNegative.set(nodeId, { complete, missing, count, literal });
      params.gh_stock_negative_original = sv(JSON.stringify(obj.element));
    }
    if (opaquePersistence && !stockPoint) params.gh_persistent_original = sv(JSON.stringify(opaquePersistence));
    if (component === GH_GRAPH_MAPPER_GUID)
      params.gh_stock_graph_mapper_archive = sv(JSON.stringify(obj.element));
    if (!mapped && (component === GH_GRAFT_TREE || component === GH_PATH_MAPPER))
      params.gh_stock_tree_archive = sv(JSON.stringify(obj.element));
    if (stockArc) stockArcImports.set(nodeId,{ archived: archivedArc,
      missing: stockArcMissingInputs(obj.lookup.get(STOCK_ARC_MISSING_MARKER.toLowerCase())),
      required: new Map(slots.flatMap(slot => {
        const param=planeCurvePort(slot);
        const declared=param ? parseFirstNumber(itemLookup(param.items).get("sourcecount"))??0 : 0;
        const count=Math.max(declared,new Set(planeCurveRows(slot).map(sourceIdentity)).size);
        return count>0 ? [[slot,count] as const] : [];
      })),
    });
    if (planeCurve) {
      params[stockArc?"gh_stock_arc_original":"gh_stock_circle_original"]=sv(JSON.stringify(obj.element));
      if(mapped){
        delete params.plane;
        if(storedPlane) params.plane=storedPlane;
        else if(!authoredPlaneCurveInputs.includes("plane")) params.plane={kind:"Plane",value:{
          origin:{x:0,y:0,z:0},x_axis:{x:1,y:0,z:0},y_axis:{x:0,y:1,z:0},normal:{x:0,y:0,z:1}}};
        params.radius=storedRadius??fv(1);
        if(stockArc){
          const radians=arcAngle?.kind==="Interval"?arcAngle:{kind:"Interval",value:{start:0,end:Math.PI}} as const;
          params.gh_arc_radians=radians;
          params.start_deg=fv(radians.value.start*RAD_TO_ARC_DEG);
          params.end_deg=fv(radians.value.end*RAD_TO_ARC_DEG);
          params.gh_stock_arc_mode=sv("literal");
        } else params.gh_stock_circle=bv(true);
        stockPlaneCurveInputs.set(nodeId,authoredPlaneCurveInputs);
      }
    }

    if (!mapped && GH_TRIG_OUTPUT.has(component)) {
      const original = findParamByNames(obj, ["Value", "x"]);
      if (original) params.gh_trig_angle_archive = sv(JSON.stringify(original.element));
    }
    if (component === GH_REMAP_GUID) {
      params.gh_stock_remap_original=sv(JSON.stringify(obj.element));
      if (kind === "math.remap") {
        Object.assign(params, remapParams);
        params.gh_stock_remap=bv(true);
        stockRemapWires.set(nodeId,requiredRemapWires);
      }
    }
    if (terminalSurface) {
      params.gh_opaque_surface_source = bv(true);
      params.gh_surface_original = sv(JSON.stringify({component:obj.element, source:{
        sourceGuid:terminalSurface.relayGuid ?? terminalSurface.sourceGuid,
        sourcePort:terminalSurface.relayGuid ? terminalSurface.relaySourceIndex : terminalSurface.sourceIndex,
        targetGuid:terminalSurface.targetParam?.guid ?? terminalSurface.targetGuid,
        targetPort:terminalSurface.targetIndex,
      }}));
    }
    if (component === GH_LIST_ITEM_GUID) {
      const container = ghArchiveEntries(obj.element).find(el => ghArchiveLabel(el) === "container");
      const entries = container && ghArchiveEntries(container);
      const portArchive = entries?.find(el => ghArchiveLabel(el) === "parameterdata");
      if (portArchive) {
        params.gh_list_item_parameter_data = sv(JSON.stringify(portArchive));
        const original = entries?.find(el => ghArchiveLabel(el) === normKey(GH_LIST_ITEM_ORIGINAL));
        const receipt = original ? readListItemParameterData(sv(textContent(original))) : undefined;
        params.gh_list_item_original = sv(receipt ? JSON.stringify(receipt) : JSON.stringify(portArchive));
      }
    }

    const explicit = explicitNumericWires.get(obj) ?? [];
    if (explicit.length) {
      const key = expressionObject ? "gh_expression_external_wires" : "gh_external_source_ports";
      params[key] = sv(JSON.stringify(explicit.map(w => ({
        sourceGuid: w.sourceGuid, sourceIndex: w.sourceIndexText, targetGuid: w.targetGuid, targetIndex: w.targetIndexText,
      }))));
    }
    if (expressionObject) {
      // Preserve the original source tree, including variable names, ordered
      // sockets, stored branches and inactive values. Evaluate is not the
      // same node: its expression may itself arrive over a live wire.
      params.gh_expression_original = sv(JSON.stringify(obj.element));
      if (archiveExpression) expressionArchives.set(nodeId,{source:archiveExpression,expected:new Map(
        pinListsFor(obj).inputs.map((p,i)=>{
          const slot=stockExpressionPin(archiveExpression.flavor,ghIndexedParam(p)??i,"in");
          const declared=parseFirstNumber(itemLookup(p.items).get("sourcecount"))??0;
          return [slot,Math.max(declared,new Set(wiresFor(p).map(sourceIdentity)).size)];
        }))});
      if (expressionLiteral !== undefined) params.expression = sv(expressionLiteral);
      if (scalarExpression && kind === SCALAR_EXPRESSION) {
        expressionChecks.set(nodeId, scalarExpression.used.map(param => ({param, wires: wiresFor(param)})));
        params.variable_slots = sv(JSON.stringify(scalarExpression.slots));
        scalarExpression.literals.forEach((value, slot) => {
          if (value !== undefined) params[`v${slot}`] = fv(value);
        });
      }
    }
    if (kind === "nurbs.loft") params.chord_length = bv(nativeLoftOptions(obj).spacing === "chord");
    if (reverseTree) params.gh_reverse_persistent = sv(JSON.stringify(reverseTree));
    if (nativeReverse && mapped && reverseValues) params.values = {kind: "FloatList", value: reverseValues};
    if (nativeDivide && mapped) {
      params.count_is_segments = bv(true);
      if (divideKinksValue !== undefined) params.gh_divide_kinks = bv(divideKinksValue);
      if (divideCountValue !== undefined && Number.isSafeInteger(divideCountValue)) params.count = iv(divideCountValue);
    }
    if (movedPoints || stockWeave || liveCurve) {
      params.gh_point_flow_original = sv(JSON.stringify({component:obj.element,
        sources:sourceRows.map(wire => ({sourceGuid:wire.relayGuid ?? wire.sourceGuid,
          sourcePort:wire.relayGuid ? wire.relaySourceIndex : wire.sourceIndex,
          targetGuid:wire.targetParam?.guid ?? wire.targetGuid,targetPort:wire.targetIndex})),
        consumers:authoredWires.filter(wire => objectOwner(wire.sourceGuid) === obj).map(wire => ({
          sourceGuid:wire.sourceGuid,sourcePort:wire.sourceIndex,
          targetGuid:wire.targetParam?.guid ?? wire.targetGuid,targetPort:wire.targetIndex})),
      }));
      if (liveCurve) params.gh_opaque_curve_source = bv(true);
    }
    if (kind === "list.move_points") {
      delete params.offset;
      if (!motionWired && motionLiteral) params.offset = vecPin(motionLiteral.x,motionLiteral.y,motionLiteral.z);
    }
    if (stockWeave && kind === "list.weave" && weavePattern) {
      params.pattern = sv(weavePattern);
      params.gh_stock_weave = bv(true);
    }
    if (nativeCull) params.gh_cull_original = sv(JSON.stringify({component:obj.element,
      sources:sourceRows.map(wire => ({sourceGuid:wire.relayGuid ?? wire.sourceGuid,
        sourcePort:wire.relayGuid ? wire.relaySourceIndex : wire.sourceIndex,
        targetGuid:wire.targetParam?.guid ?? wire.targetGuid,targetPort:wire.targetIndex}))}));
    if (cullStored) params.gh_cull_pattern_persistent = sv(JSON.stringify(cullStored));
    if (nativeCull && mapped) {
      if (cullMask) params.pattern = {kind:"BoolList",value:cullMask};
      if (cullPattern) {
        const invert = parseBoolText(itemLookup(cullPattern.items).get("invertbooleans"));
        if (invert !== undefined) params.invert = bv(invert);
      }
    }
    if (divideCountTree) params.gh_divide_count_persistent = sv(JSON.stringify(divideCountTree));
    if (divideKinksTree) params.gh_divide_kinks_persistent = sv(JSON.stringify(divideKinksTree));
    if (liveBase) delete params.center;
    if (unitAxis && mapped && !multiFactor) {
      if (factorValue !== undefined) params[unitAxis] = fv(factorValue);
      else if (!factorTree && factorRaw === undefined) params[unitAxis] = fv(1);
    }
    if (factorTree && (multiFactor || factorValue === undefined)) {
      delete params.factor;
      params.gh_factor_persistent = sv(JSON.stringify(factorTree));
    }
    if (hasRangeDomain && domainWires.length) {
      const domain = domainParam(obj, "domain");
      const original = domain && ghPersistentData(domain.element);
      if (original) {
        delete params.domain;
        params.gh_range_domain_persistent = sv(JSON.stringify(original));
      }
      // Keep authored endpoints even for a source whose object is missing.
      params.gh_range_domain_sources = sv(JSON.stringify(domainWires.map(wire => ({
        guid: wire.relayGuid ?? wire.sourceGuid, port: wire.relayGuid ? wire.relaySourceIndex : wire.sourceIndex,
      }))));
    }
    if (panelDomain || liveRange || component === GH_CONSTRUCT_DOMAIN_GUID || component === GH_DECONSTRUCT_DOMAIN_GUID) {
      params.gh_domain_original = sv(JSON.stringify({component: obj.element, wires: domainAuthoredWires.get(obj) ?? []}));
    }
    if (panelDomain) {
      params.start = fv(panelDomain.start);
      params.end = fv(panelDomain.end);
    } else if (kind === "list.range" && hasRangeDomain && !domainWires.length) {
      const domain = domainParam(obj, "domain");
      const tree = domain && ghPersistentData(domain.element);
      // GHX encodes the same interval as an A/B item instead of the binary
      // decoder's comma-separated datum; do not concatenate its endpoints.
      if (tree && !ghDataHasMultipleValues(tree)) {
        const leaves = ghArchiveEntries(tree).filter(branch => ghArchiveLabel(branch) === "branch")
          .flatMap(ghArchiveEntries).filter(leaf => ghArchiveLabel(leaf) === "item");
        const data = leaves.flatMap(ghArchiveEntries).filter(item => ghArchiveLabel(item) === "interval");
        const interval = data.length === 1 ? data[0] : undefined;
        const endpoint = (axis: string) => interval?.children.find(child => child.tag.toLowerCase() === axis);
        const a = endpoint("a"), b = endpoint("b");
        const start = a && ghSingleNumber(textContent(a)), end = b && ghSingleNumber(textContent(b));
        if (start !== undefined && end !== undefined) {
          params.start = fv(start);
          params.end = fv(end);
          const mode = obj.lookup.get("tomo3drangeliteralsteps");
          const stepsParam = domainParam(obj, "steps");
          if ((mode === "Int" || mode === "Float") && !sourceRows.length && stepsParam && interval &&
              getAttrCI(interval, ["type_code", "type", "typecode"]) === "60") {
            const stepsTree = ghPersistentData(stepsParam.element);
            const branches = stepsTree && ghArchiveEntries(stepsTree).filter(item => ghArchiveLabel(item) === "branch");
            const leaves = stepsTree && branches?.length === 1 && !ghDataHasMultipleValues(stepsTree)
              ? ghArchiveEntries(branches[0]).filter(item => ghArchiveLabel(item) === "item") : [];
            const [datum, ...extra] = leaves.length === 1 ? ghArchiveEntries(leaves[0]) : [];
            if (datum && !extra.length && !datum.children.length && ghArchiveLabel(datum) === "number" &&
                getAttrCI(datum, ["type_code", "type", "typecode"]) === "3") {
              const steps = ghSingleNumber(textContent(datum));
              if (steps !== undefined && Number.isInteger(steps) && steps > 0 && steps <= 2147483647) {
                params.count = mode === "Float" ? fv(steps) : iv(steps);
                params.count_is_steps = bv(true);
              }
            }
          }
        }
      }
    } else if (kind === "math.construct_domain") {
      for (const pin of ["start", "end"] as const) {
        const param = domainParam(obj, pin);
        const value = param && ghSingleNumber(paramScalarText(param));
        if (value !== undefined) params[pin] = fv(value);
      }
    } else if (kind === "math.deconstruct_domain" && literalDeconstruct) {
      params.domain = { kind: "Interval", value: literalDeconstruct };
    } else if (kind === "list.domain_range") {
      const stepsParam = domainParam(obj, "steps");
      const steps = stepsParam && ghSingleNumber(paramScalarText(stepsParam));
      if (steps !== undefined) params.steps = fv(steps);
    }
    if (component === GH_NUMBER_PARAM_GUID) {
      const original = numberArchive;
      if (original) {
        // Generic unmapped summaries only capture the first "number".
        // Preserve the complete ordered GH tree, including empty branches.
        delete params.number;
        params.gh_number_persistent = sv(JSON.stringify(original));
        if (numberTreeMarkers.length > 1) params.gh_number_tree_markers = sv(JSON.stringify(numberTreeMarkers));
        if (kind === "input.float_tree" && nativeNumberTree) {
          params.values = {kind:"FloatTree",value:nativeNumberTree};
        } else if (!incoming.get(obj)?.length && marker === undefined) {
          const values = ghLiteralNumberValues(obj, original);
          if (values) numberLiterals.set(nodeId, {values, consumers: []});
        }
      }
    }
    if (component === GH_PANEL_GUID) {
      params.gh_stock_panel_archive = sv(JSON.stringify(obj.element));
      const rows = incoming.get(obj) ?? [];
      const missing = rows.filter(row=>!objectOwner(row.sourceGuid)).map(row=>row.sourceGuid);
      const declared = Math.max(parseFirstNumber(obj.lookup.get("sourcecount")) ?? 0, rows.length);
      if (declared) stockPanelSources.set(nodeId,{declared,missing});
      // A Panel is authored text, even if it looks numeric. Keep exact text
      // (and any stored tree), without truncating it to the generic summary.
      const text = findItemElement(obj.element, ["UserText"], { skipParams: true, skipNestedObjects: true });
      const authored = text && textContent(text);
      if (authored !== undefined) params.user_text = sv(authored);
      const unresolvedConsumer = parseBoolText(obj.lookup.get("tomounresolvedpanelconsumer")) === true;
      if (unresolvedConsumer) params.gh_panel_unresolved_consumer = bv(true);
      const panelTree = ghPersistentData(obj.element);
      if (panelTree) params.gh_panel_persistent = sv(JSON.stringify(panelTree));
      // Multiple lines are separate items only with Multiline Data off.
      // Parse every row: an empty (including trailing) or text row is data,
      // not a separator to discard from a numeric sequence.
      if (authored !== undefined && !panelTree && !unresolvedConsumer && !incoming.get(obj)?.length &&
          (parseFirstNumber(obj.lookup.get("sourcecount")) ?? 0) === 0) {
        const multiline = /[\r\n]/.test(authored);
        const rows = multiline
          ? parseBoolText(obj.lookup.get("multiline")) === false ? authored.split(/\r\n|\r|\n/) : []
          : [authored];
        const booleans = rows.map(blueprintBooleanToken);
        if (!mapped && booleans.length && booleans.every((bit): bit is boolean => bit !== null)) {
          booleanPanels.set(nodeId, {values:booleans, consumers:[], label:obj.nickName.trim() || readableGhLabel(obj)});
        }
        const values = rows.map(ghSingleNumber);
        if (values.length && values.every((value): value is number => value !== undefined)) {
          numberLiterals.set(nodeId, { values, consumers: [], panelLabel: obj.nickName.trim() || readableGhLabel(obj) });
        }
      }
    }
    if (multiBase) {
      // Keep the entire parsed tree for round trips, not the generic
      // unmapped summary (which only captures the first scalar).
      delete params.base;
      params.gh_base_persistent = sv(JSON.stringify(multiBase));
    }
    // A standalone GH Curve may contain only a Rhino document reference.
    // Never let either evaluator substitute the catalog's sample polyline.
    if (kind === "curve.polyline" && !params.points_json) {
      params.points_json = sv("[]");
      warnings.push(
        `Curve parameter '${readableGhLabel(obj)}' (${obj.instanceGuid || nodeId}) has no supported point data. ` +
        "External Rhino object IDs cannot be resolved here. This profile is empty. Select a scene polyline and this node, then choose Copy Selected Curve (复制选中曲线), or reconnect a source Curve directly.",
      );
    }
    let label: string | null;
    if (kind === "input.float_slider" || kind === "input.int_slider") {
      const output = pinListsFor(obj).outputs[0];
      const stored = ghSingleNumber(getItemOrParam(obj, ["Value", "Current", "Amount"]) ?? "");
      if (isNegativeScalar(params.value) && stored === params.value.value && (!output || !hasGhTreeModifiers(output.items)))
        authoredScalarSliders.add(nodeId);
      label = sliderLabel(obj);
    } else if (panelDomain) {
      label = obj.nickName.trim() || readableGhLabel(obj);
    } else if (!mapped) {
      label = readableGhLabel(obj);
      // Report the component's own identity from the file (never an
      // invented GUID) plus the port-gate reason when one applies.
      const identity = [
        obj.componentGuid ? `ID_Guid=${obj.componentGuid}` : "",
        obj.typeName ? `Type=${obj.typeName}` : "",
        obj.name ? `Name=${obj.name}` : "",
        obj.nickName ? `NickName=${obj.nickName}` : "",
        obj.instanceGuid ? `InstanceGuid=${obj.instanceGuid}` : "",
      ].filter(Boolean);
      const typeRef = identity.length > 0 ? identity.join(", ") : lastTypeSegment(obj.typeName);
      const literal = numberLiterals.get(nodeId);
      if (literal) literal.warning = warnings.length;
      const boolPanel = booleanPanels.get(nodeId);
      if (boolPanel) boolPanel.warning = warnings.length;
      if (!negative && !deconstructPoint && !rotate3d && !dispatch) {
        const message=`Unmapped Grasshopper component '${readableGhLabel(obj)}' (${typeRef}) preserved as '${GH_UNMAPPED_KIND}'${reason ? `: ${reason}` : ""}.`;
        if(component===GH_PANEL_GUID)stockPanelWarnings.set(nodeId,message);
        warnings.push(message);
      }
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
      const stockInputs: Record<string, string> = {};
      const stockOutputs: Record<string, string> = {};
      const stockStream = isStockStreamGuid(component);
      lists.inputs.forEach((p, i) => {
        const stockSlot = archiveExpression && stockExpressionPin(archiveExpression.flavor,ghIndexedParam(p)??i,"in");
        const pinId = stockSlot ? stockSlot==="formula"?"expression":stockSlot
          : stockList ? stockListPin(stockList,"in",ghIndexedParam(p)??i) ?? `in_${i}`
          : opaqueCnr ? stockCircleCnrPin(opaqueCnr,"in",ghIndexedParam(p)??i) ?? `in_${i}`
          : dispatch ? stockDispatchPin(ghIndexedParam(p)??i,"in")
          : constructPlane ? constructPlanePin(ghIndexedParam(p)??i,"in")
          : area ? stockAreaPin(ghIndexedParam(p)??i,"in")
          : rotate3d ? rotate3dPin(ghIndexedParam(p)??i,"in")
          : deconstructPoint ? deconstructPointPin(ghIndexedParam(p) ?? i,"in")
          : negative ? stockNegativePin(ghIndexedParam(p) ?? i, false)
          : component === GH_LIST_ITEM_GUID ? listItemPin(p.element, i, "in") : uniquePinId(p.name || p.nickName, usedIn, `in_${i}`);
        inputs.set(pinId, pinId);
        if (stockStream) stockInputs[p.guid] = pinId;
      });
      // Standalone parameters can get their source from an archive-level
      // Wire instead of a serialized Source item on the parameter itself.
      if (inputs.size === 0 && incoming.has(obj)) {
        if (liveCurve) inputs.set("curve", "curve");
        if (component === GH_NUMBER_PARAM_GUID) inputs.set("number", "number");
        if (component === GH_PANEL_GUID) inputs.set("panel", "panel");
      }
      if (liveCurve && !lists.outputs.length) outputs.set("curve", "curve");
      if (component === GH_STOCK_BOOLEAN_GUID) {
        inputs.clear(); outputs.clear();
        inputs.set("value","value"); outputs.set("value","value");
      }
      if (component !== GH_STOCK_BOOLEAN_GUID) lists.outputs.forEach((p, i) => {
        const pinId = archiveExpression ? stockExpressionPin(archiveExpression.flavor,ghIndexedParam(p)??i,"out")
          : stockList ? stockListPin(stockList,"out",ghIndexedParam(p)??i) ?? `out_${i}`
          : opaqueCnr ? stockCircleCnrPin(opaqueCnr,"out",ghIndexedParam(p)??i) ?? `out_${i}`
          : dispatch ? stockDispatchPin(ghIndexedParam(p)??i,"out")
          : constructPlane ? constructPlanePin(ghIndexedParam(p)??i,"out")
          : area ? stockAreaPin(ghIndexedParam(p)??i,"out")
          : rotate3d ? rotate3dPin(ghIndexedParam(p)??i,"out")
          : deconstructPoint ? deconstructPointPin(ghIndexedParam(p) ?? i,"out")
          : negative ? stockNegativePin(ghIndexedParam(p) ?? i, true)
          : component === GH_LIST_ITEM_GUID ? listItemPin(p.element, i, "out") : uniquePinId(p.name || p.nickName, usedOut, `out_${i}`);
        outputs.set(pinId, pinId);
        if (stockStream) stockOutputs[pinId] = p.guid;
      });
      if (stockStream) params.gh_stock_stream_archive = sv(JSON.stringify({
        root: obj.element, inputs: stockInputs, outputs: stockOutputs,
      }));
      unmappedPinsByNodeId.set(nodeId, { inputs, outputs });
    }
  }

  const nodeByGuidObject = (guid: string): { obj: GhObjectInfo; nodeId: string } | undefined => {
    const obj = objectByGuid.get(cleanGuid(guid).toLowerCase());
    if (!obj) return undefined;
    const nodeId = nodeIdByGuid.get(cleanGuid(obj.instanceGuid).toLowerCase());
    return nodeId ? { obj, nodeId } : undefined;
  };

  const wires: Wire[] = [];
  const wireKeys = new Set<string>();
  const hasPanelLiterals = [...numberLiterals.values()].some(literal => literal.panelLabel !== undefined);
  const authoredNumericSources = new Map<string, Set<string>>();
  const socketKey = (node: string, pin: string) => `${node}\0${pin}`;
  type SectionSource = { node: string; port: string; list: boolean; relayGuid?: string };
  const loftInputs = new Map<string, SectionSource[]>();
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
    const sourceExpression = expressionArchives.get(sourceNodeId)?.source;
    if(sourceExpression && kind!==SCALAR_EXPRESSION)
      return stockExpressionPin(sourceExpression.flavor,sourceParam?ghIndexedParam(sourceParam)??lists?.outputs.indexOf(sourceParam)??0:sourceIndex??0,"out");
    const sourceList = stockLists.get(sourceNodeId);
    if (sourceList?.flavor === "vector") return (sourceIndex ?? 0) === 0 ? "vec" : undefined;
    if (sourceList) {
      const ordinal = sourceParam ? lists?.outputs.indexOf(sourceParam) ?? -1 : sourceIndex ?? 0;
      return ordinal < 0 ? undefined : stockListPin(sourceList, "out", sourceParam ? ghIndexedParam(sourceParam) ?? ordinal : ordinal);
    }
    const sourceDomain2 = divideDomains2.get(sourceNodeId);
    if (sourceDomain2) {
      const ordinal = sourceParam ? lists?.outputs.indexOf(sourceParam) ?? -1 : sourceIndex ?? 0;
      return stockDivideDomain2Pin(sourceDomain2, "out", sourceParam ? ghIndexedParam(sourceParam) ?? ordinal : ordinal);
    }
    const sourceCnr = circleCnrs.get(sourceNodeId);
    if (sourceCnr) {
      const ordinal = sourceParam ? lists?.outputs.indexOf(sourceParam) ?? -1 : sourceIndex ?? 0;
      return ordinal < 0 ? undefined : stockCircleCnrPin(sourceCnr, "out", sourceParam ? ghIndexedParam(sourceParam) ?? ordinal : ordinal);
    }
    if (dispatches.has(sourceNodeId))
      return stockDispatchPin(sourceParam ? ghIndexedParam(sourceParam) ?? lists?.outputs.indexOf(sourceParam) ?? 0 : sourceIndex ?? 0,"out");
    if (constructPlanes.has(sourceNodeId))
      return constructPlanePin(sourceParam ? ghIndexedParam(sourceParam) ?? lists?.outputs.indexOf(sourceParam) ?? 0 : sourceIndex ?? 0,"out");
    if (areaArchives.has(sourceNodeId))
      return stockAreaPin(sourceParam ? ghIndexedParam(sourceParam) ?? lists?.outputs.indexOf(sourceParam) ?? 0 : sourceIndex ?? 0,"out");
    if (sourceObj.componentGuid.toLowerCase() === GH_ROTATE3D_GUID)
      return rotate3dPin(sourceParam ? ghIndexedParam(sourceParam) ?? lists?.outputs.indexOf(sourceParam) ?? 0 : sourceIndex ?? 0,"out");
    if (sourceObj.componentGuid.toLowerCase() === GH_DECONSTRUCT_POINT_GUID)
      return deconstructPointPin(sourceParam ? ghIndexedParam(sourceParam) ?? lists?.outputs.indexOf(sourceParam) ?? 0 : sourceIndex ?? 0,"out");
    if (sourceObj.componentGuid.toLowerCase() === GH_STOCK_BOOLEAN_GUID)
      return (sourceIndex ?? 0) === 0 ? "value" : undefined;
    if (sourceObj.componentGuid.toLowerCase() === GH_STOCK_POINT_GUID)
      return (sourceIndex ?? 0) === 0 ? "vec" : undefined;
    if (sourceObj.componentGuid.toLowerCase() === GH_NEGATIVE_GUID)
      return stockNegativePin(sourceParam ? ghIndexedParam(sourceParam) ?? lists?.outputs.indexOf(sourceParam) ?? 0 : sourceIndex ?? 0, true);
    if ((kind==="curve.arc_plane" || kind===GH_UNMAPPED_KIND) && sourceObj.componentGuid.toLowerCase()===GH_ARC_GUID)
      return stockArcPort(sourceParam,sourceIndex,"Output");
    if (kind==="math.remap" && sourceObj.componentGuid.toLowerCase()===GH_REMAP_GUID)
      return stockRemapPort(sourceParam,sourceIndex,"Output");
    if (spec) {
      const outputs = spec.outputs.filter((p) => p.pin_type !== "Exec");
      if(kind==="curve.circle_plane"&&sourceObj.componentGuid.toLowerCase()===GH_CIRCLE_PLANE_GUID)
        return (sourceParam ? ghIndexedParam(sourceParam) ?? lists?.outputs.indexOf(sourceParam) : sourceIndex??0)===0
          ? "curve" : undefined;
      const trig = kind === "math.sin_cos" ? GH_TRIG_OUTPUT.get(sourceObj.componentGuid.toLowerCase()) : undefined;
      if (trig) return (sourceParam ? lists?.outputs.indexOf(sourceParam) : sourceIndex ?? 0) === 0 ? trig : undefined;
      if (kind === "list.get_float" && sourceObj.componentGuid.toLowerCase() === GH_LIST_ITEM_GUID) {
        return (sourceParam ? ghIndexedParam(sourceParam) : sourceIndex ?? 0) === 0 ? "value" : undefined;
      }
      if (kind === SCALAR_EXPRESSION) {
        return sourceParam ? ghIndexedParam(sourceParam) === 0 ? "result" : undefined
          : sourceIndex === undefined || sourceIndex === 0 ? "result" : undefined;
      }
      if (kind === "list.reverse_float" && sourceObj.componentGuid.toLowerCase() === GH_REVERSE_LIST_GUID) {
        return nativeReverseListPort(sourceParam, sourceIndex, "Output") ? "values" : undefined;
      }
      if (kind === "list.move_points" || (kind === "list.weave" && sourceObj.componentGuid.toLowerCase() === GH_WEAVE_GUID)) {
        return stockPointPort(sourceObj.componentGuid.toLowerCase(),sourceParam,sourceIndex,"Output");
      }
      if (kind === "list.cull_bool_points" && sourceObj.componentGuid.toLowerCase() === GH_CULL_PATTERN_GUID) {
        return nativeCullPort(sourceParam, sourceIndex, "Output");
      }
      if (kind === "list.curve_divide" && sourceObj.componentGuid.toLowerCase() === GH_DIVIDE_CURVE_GUID) {
        return nativeDividePort(sourceParam, sourceIndex, "Output");
      }
      if (kind === "math.construct_domain" || kind === "math.deconstruct_domain") {
        const component = sourceObj.componentGuid.toLowerCase();
        return component === GH_PANEL_GUID ? "domain" : nativeDomainOutput(component, sourceParam, sourceIndex);
      }
      let pin = sourceParam ? matchPinByParam(outputs, sourceParam) : undefined;
      if (!pin && sourceParam && lists) {
        const idx = lists.outputs.indexOf(sourceParam);
        if (idx >= 0) pin = outputs[idx];
      }
      if (!pin && sourceIndex !== undefined) pin = outputs[Math.trunc(sourceIndex)];
      // Single-output components (e.g. a GH Box whose output param is
      // named "Box") can only feed their one output pin.
      if (!pin && outputs.length === 1) pin = outputs[0];
      // A named source param that matches no output pin must not silently
      // fall back to the first output; only param-less candidates may.
      if (!pin && sourceParam) return undefined;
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
    targetComponent: string | undefined,
  ): string | undefined => {
    const kind = kindByNodeId.get(targetNodeId) ?? "";
    const spec = specByKind.get(kind);
    const lists = pinListsByNodeId.get(targetNodeId);
    const targetExpression = expressionArchives.get(targetNodeId)?.source;
    if(targetExpression && kind!==SCALAR_EXPRESSION){
      const slot=stockExpressionPin(targetExpression.flavor,targetParam?ghIndexedParam(targetParam)??lists?.inputs.indexOf(targetParam)??0:targetIndex??0,"in");
      return slot==="formula"?"expression":slot;
    }
    const targetList = stockLists.get(targetNodeId);
    if (targetList?.flavor === "vector") return (targetIndex ?? 0) === 0 ? "vec" : undefined;
    if (targetList) {
      const ordinal = targetParam ? lists?.inputs.indexOf(targetParam) ?? -1 : targetIndex ?? 0;
      return ordinal < 0 ? undefined : stockListPin(targetList, "in", targetParam ? ghIndexedParam(targetParam) ?? ordinal : ordinal);
    }
    const targetDomain2 = divideDomains2.get(targetNodeId);
    if (targetDomain2) {
      const ordinal = targetParam ? lists?.inputs.indexOf(targetParam) ?? -1 : targetIndex ?? 0;
      return stockDivideDomain2Pin(targetDomain2, "in", targetParam ? ghIndexedParam(targetParam) ?? ordinal : ordinal);
    }
    const targetCnr = circleCnrs.get(targetNodeId);
    if (targetCnr) {
      const ordinal = targetParam ? lists?.inputs.indexOf(targetParam) ?? -1 : targetIndex ?? 0;
      const pin = ordinal < 0 ? undefined : stockCircleCnrPin(targetCnr, "in",
        targetParam ? ghIndexedParam(targetParam) ?? ordinal : ordinal);
      return kind === GH_UNMAPPED_KIND || pin === "center" || pin === "radius" || pin === "segments" ? pin : undefined;
    }
    if (dispatches.has(targetNodeId))
      return stockDispatchPin(targetParam ? ghIndexedParam(targetParam) ?? lists?.inputs.indexOf(targetParam) ?? 0 : targetIndex ?? 0,"in");
    if (constructPlanes.has(targetNodeId))
      return constructPlanePin(targetParam ? ghIndexedParam(targetParam) ?? lists?.inputs.indexOf(targetParam) ?? 0 : targetIndex ?? 0,"in");
    if (areaArchives.has(targetNodeId))
      return stockAreaPin(targetParam ? ghIndexedParam(targetParam) ?? lists?.inputs.indexOf(targetParam) ?? 0 : targetIndex ?? 0,"in");
    if (targetComponent === GH_ROTATE3D_GUID)
      return rotate3dPin(targetParam ? ghIndexedParam(targetParam) ?? lists?.inputs.indexOf(targetParam) ?? 0 : targetIndex ?? 0,"in");
    if (targetComponent === GH_DECONSTRUCT_POINT_GUID)
      return deconstructPointPin(targetParam ? ghIndexedParam(targetParam) ?? lists?.inputs.indexOf(targetParam) ?? 0 : targetIndex ?? 0,"in");
    if (targetComponent === GH_STOCK_BOOLEAN_GUID)
      return (targetIndex ?? 0) === 0 ? "value" : undefined;
    if (targetComponent === GH_STOCK_POINT_GUID)
      return kind === GH_UNMAPPED_KIND && (targetIndex ?? 0) === 0 ? "vec" : undefined;
    if (targetComponent === GH_NEGATIVE_GUID)
      return stockNegativePin(targetParam ? ghIndexedParam(targetParam) ?? lists?.inputs.indexOf(targetParam) ?? 0 : targetIndex ?? 0, false);
    if(((kind==="curve.arc_plane"||kind===GH_UNMAPPED_KIND)&&targetComponent===GH_ARC_GUID)||
       (kind==="curve.circle_plane"&&targetComponent===GH_CIRCLE_PLANE_GUID))
      return stockArcPort(targetParam,targetIndex,"Input");
    if (kind==="math.remap" && targetComponent===GH_REMAP_GUID)
      return stockRemapPort(targetParam,targetIndex,"Input");
    if (spec) {
      const inputs = spec.inputs.filter((p) => p.pin_type !== "Exec");
      if (kind === "math.sin_cos" && targetComponent && GH_TRIG_OUTPUT.has(targetComponent))
        return nativeStockTrigInput(targetParam, targetIndex) ? "angle_deg" : undefined;
      if (kind === "list.get_float" && targetComponent === GH_LIST_ITEM_GUID) {
        const slot = targetParam ? ghIndexedParam(targetParam) : targetIndex ?? 0;
        return slot === 0 ? "values" : slot === 1 ? "index" : undefined;
      }
      if (kind === SCALAR_EXPRESSION) {
        const index = targetParam ? ghIndexedParam(targetParam) : targetIndex;
        const pin = stockExpressionPin(targetComponent===GH_EVALUATE_GUID?"evaluate":"expression",index??-1,"in");
        return pin==="v0"||pin==="v1"?pin:undefined;
      }
      if (kind === "math.pow" && targetComponent === GH_POWER_GUID) {
        const slot = targetParam ? ghIndexedParam(targetParam) : targetIndex;
        if (slot !== undefined) return GH_POWER_INPUT_PINS[slot];
      }
      if (kind === "list.reverse_float" && targetComponent === GH_REVERSE_LIST_GUID) {
        return nativeReverseListPort(targetParam, targetIndex, "Input") ? "values" : undefined;
      }
      if (targetComponent && (kind === "list.move_points" || (kind === "list.weave" && targetComponent === GH_WEAVE_GUID))) {
        return stockPointPort(targetComponent,targetParam,targetIndex,"Input");
      }
      if (kind === "list.cull_bool_points" && targetComponent === GH_CULL_PATTERN_GUID) {
        return nativeCullPort(targetParam, targetIndex, "Input");
      }
      if (kind === "list.curve_divide" && targetComponent === GH_DIVIDE_CURVE_GUID) {
        return nativeDividePort(targetParam, targetIndex, "Input");
      }
      if (targetComponent === GH_SPHERE_GUID && kind === "solid.sphere") return nativeSphereInput(targetParam, targetIndex);
      if (targetComponent === GH_SERIES_GUID && kind === "list.series" && targetParam && isStockSeriesCount(targetParam)) return "count";
      const axis = targetComponent && GH_UNIT_VECTOR_AXES.get(targetComponent);
      if (axis && kind === "math.make_vec3") {
        return nativeUnitVectorFactor(targetParam, targetIndex) ? axis : undefined;
      }
      if (kind === "nurbs.loft") return nativeLoftInput(targetParam, targetIndex) === "curves" ? "curves" : undefined;
      if (kind === "list.range") return nativeRangeInput(targetParam, targetIndex) === "count" ? "count" : undefined;
      if (kind === "list.domain_range" || kind === "math.construct_domain" || kind === "math.deconstruct_domain") {
        return nativeDomainPort(targetComponent, targetParam, targetIndex);
      }
      if (targetParam) {
        // Transform kinds remap GH ports by name first (see
        // TRANSFORM_TARGET_PINS); a null entry means "no catalog pin".
        const remap = TRANSFORM_TARGET_PINS[kind];
        if (remap) {
          for (const key of [normKey(targetParam.name), normKey(targetParam.nickName)]) {
            if (key && key in remap) {
              const pinId = remap[key];
              return pinId ? inputs.find((p) => p.id === pinId)?.id : undefined;
            }
          }
        }
        const pin = matchPinByParam(inputs, targetParam);
        if (pin) return pin.id;
        // GH port order != catalog pin order for transforms: never guess
        // by index there. For other kinds keep the legacy index fallback.
        if (kind.startsWith("transform.")) return undefined;
        if (inputs.length === 1) return inputs[0].id;
        if (lists) {
          const idx = lists.inputs.indexOf(targetParam);
          if (idx >= 0 && inputs[idx]) return inputs[idx].id;
        }
        return undefined;
      }
      let pin: (typeof inputs)[number] | undefined;
      if (targetIndex !== undefined) pin = inputs[Math.trunc(targetIndex)];
      return (pin ?? inputs[0])?.id;
    }
    if (kind === GH_UNMAPPED_KIND && targetComponent === GH_RANGE_GUID) {
      const authored = nativeRangeInput(targetParam, targetIndex);
      if (authored) return authored === "domain" ? "domain" : "steps";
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

  // A param GUID may identify a valid component even when the opposite
  // end is gone. Report the owner and authored port, never a guessed pin.
  function describeEnd(side: "source" | "target", guid: string, id?: string, param?: GhParamInfo) {
    if (!id) return guid ? `unresolved ${side} '${guid}'` : `missing ${side}`;
    const port = param?.name || param?.nickName;
    return `${side} '${id}${port ? "." + port : ""}'`;
  }

  const nodeById = new Map(nodes.map(node => [node.id, node]));
  const numericTransformSockets = new Set<string>();
  const radianWires = new Map<string, Wire[]>();
  const radianTrigWires = new Map<string, Wire[]>();
  const stepsAdapters = new Map<string, { wire: Wire; expression: string; sourceGuid: string; portGuid: string }>();
  const panelOutCounts = new Map<string,number>();
  const vectorInputs = new Map<string, { resolved: Set<string>; wires: Wire[] }>();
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
    if (sourceNodeId && sourceObj?.componentGuid.toLowerCase() === GH_PANEL_GUID)
      panelOutCounts.set(sourceNodeId,(panelOutCounts.get(sourceNodeId)??0)+1);
    // Record unresolved authored consumers too. Their absence from the
    // final wire list is not evidence that a singleton is scalar.
    const literal = sourceNodeId ? numberLiterals.get(sourceNodeId) : undefined;
    const usage = literal?.consumers.length;
    literal?.consumers.push(undefined);
    const boolPanel = sourceNodeId ? booleanPanels.get(sourceNodeId) : undefined;
    const boolUsage = boolPanel?.consumers.length;
    boolPanel?.consumers.push(false);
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
    const targetObj = targetParamOwner?.obj ?? objectByGuid.get(candidate.targetGuid.toLowerCase());
    const targetComponent = targetObj?.componentGuid.toLowerCase();
    const toSpec = targetNodeId ? specByKind.get(kindByNodeId.get(targetNodeId) ?? "") : undefined;
    const exprTarget = targetObj && toSpec?.kind === SCALAR_EXPRESSION ? expressionTarget(targetObj, candidate) : undefined;
    const exactSlot = exprTarget && validExpressionIndex(candidate.targetIndexText, candidate.targetIndex) &&
      (candidate.targetIndex === undefined || candidate.targetIndex === ghIndexedParam(exprTarget));
    const authoredNumeric = candidate.explicit && isStandaloneNumeric(targetComponent);
    const numericSlot = !authoredNumeric || validExpressionIndex(candidate.targetIndexText, candidate.targetIndex) &&
      (candidate.targetIndex ?? 0) === 0;
    const sourceAddress = (toSpec?.kind !== SCALAR_EXPRESSION && !authoredNumeric) || expressionSource(candidate);
    const fromPin = sourceNodeId && sourceObj && sourceAddress
      ? resolveSourcePin(sourceNodeId, sourceObj, sourceParam, candidate.sourceIndex)
      : undefined;
    const toPin = targetNodeId && numericSlot && (toSpec?.kind !== SCALAR_EXPRESSION || exactSlot)
      ? resolveTargetPin(targetNodeId, exprTarget ?? targetParam, candidate.targetIndex, targetComponent) : undefined;
    const authoredParam = targetParam ?? (targetNodeId && candidate.targetIndex !== undefined
      ? pinListsByNodeId.get(targetNodeId)?.inputs[candidate.targetIndex] : undefined);
    const rotateTarget = targetNodeId ? stockRotates.get(targetNodeId) : undefined;
    const negativeTarget = targetNodeId ? stockNegative.get(targetNodeId) : undefined;
    const consumerType = toPin && (literal || hasPanelLiterals)
      ? (negativeTarget?.complete && !negativeTarget.missing && negativeTarget.count === 1 && toPin === "a" ||
         rotateTarget?.archive.canonical && !rotateTarget.modified && !rotateTarget.archive.missing.has("angle") &&
           rotateTarget.counts.get("angle")===1 && toPin==="angle")
        ? "Float" : ghNumberConsumerType(toSpec, targetComponent, authoredParam, toPin) : undefined;
    if (hasPanelLiterals && targetNodeId && toPin && (consumerType === "Float" || consumerType === "SeriesCount" || consumerType === "ReverseNumbers")) {
      // A missing or incompatible source still occupies this authored socket.
      // Normalize duplicate archive/embedded descriptions of the same edge.
      const key = socketKey(targetNodeId, toPin);
      const sources = authoredNumericSources.get(key) ?? new Set<string>();
      sources.add(sourceNodeId && fromPin
        ? `${socketKey(sourceNodeId, fromPin)}\0${candidate.relayGuid ?? ""}`
        : socketKey(sourceKey, String(candidate.sourceIndex ?? 0)));
      authoredNumericSources.set(key, sources);
    }
    if (!sourceNodeId || !targetNodeId) {
      warnings.push(
        `Skipped Grasshopper wire: ${describeEnd("source", candidate.sourceGuid, sourceNodeId, sourceParam)}` +
        ` -> ${describeEnd("target", candidate.targetGuid, targetNodeId, targetParam)}.`,
      );
      continue;
    }
    if (sourceNodeId === targetNodeId) {
      warnings.push(`Skipped Grasshopper self-wire on node '${sourceNodeId}'.`);
      continue;
    }
    if (!toPin && kindByNodeId.get(targetNodeId) === "list.range") {
      warnings.push(`Skipped Grasshopper Range input wire on '${targetNodeId}': only numeric Steps can be live; the Domain must be literal.`);
      continue;
    }
    if (!fromPin || !toPin) {
      const missing = !fromPin && !toPin ? "source and target" : !fromPin ? "source" : "target";
      warnings.push(
        `Skipped Grasshopper wire: ${describeEnd("source", candidate.sourceGuid, sourceNodeId, sourceParam)}` +
        ` -> ${describeEnd("target", candidate.targetGuid, targetNodeId, targetParam)}: no mappable pins on ${missing}.`,
      );
      continue;
    }
    // Type compatibility for mapped endpoints.
    const fromSpec = specByKind.get(kindByNodeId.get(sourceNodeId) ?? "");
    const fromType = fromSpec?.kind==="math.remap" && fromPin==="clipped" &&
      sourceObj?.componentGuid.toLowerCase()===GH_REMAP_GUID ? "Float" : fromSpec?.outputs.find((p) => p.id === fromPin)?.pin_type;
    const toType = toSpec?.kind==="math.remap" && targetComponent===GH_REMAP_GUID &&
      (toPin==="source_domain"||toPin==="target_domain") ? "Interval" : toSpec?.inputs.find((p) => p.id === toPin)?.pin_type;
    const stockAngle = targetComponent === GH_ROTATE_GUID && toSpec?.kind === "transform.rotate_axis" && toPin === "angle_deg";
    const stockTrig = targetComponent !== undefined && GH_TRIG_OUTPUT.has(targetComponent) && toSpec?.kind === "math.sin_cos" && toPin === "angle_deg";
    const stockFactor = isStockScaleFactor(targetComponent, toSpec?.kind, toPin);
    const stockCull = targetComponent === GH_CULL_PATTERN_GUID && toSpec?.kind === "list.cull_bool_points";
    if (boolPanel && boolUsage !== undefined) {
      boolPanel.consumers[boolUsage] = stockCull && toPin === "pattern" &&
        (candidate.sourceIndex === undefined || candidate.sourceIndex === 0);
    }
    const cullItem = stockCull && ((toPin === "pattern" && fromType === "Bool") ||
      (toPin === "points" && fromType === "Vec3"));
    if (stockAngle || stockFactor) numericTransformSockets.add(socketKey(targetNodeId, toPin));
    const uniformNumericFactor = stockFactor && (fromType === "Float" || fromType === "Int" || fromType === "FloatList");
    if (literal && usage !== undefined) {
      if (literal.panelLabel === undefined || candidate.sourceIndex === undefined || candidate.sourceIndex === 0) {
        literal.consumers[usage] = consumerType;
      }
    }
    const preservedNumberSource = sourceObj?.componentGuid.toLowerCase() === GH_NUMBER_PARAM_GUID;
    if (toSpec?.kind === "list.range" && toPin === "count" && fromType !== "Int" && fromType !== "Float" &&
        !preservedNumberSource && sourceObj?.componentGuid.toLowerCase() !== GH_PANEL_GUID) {
      warnings.push(`Skipped Grasshopper Range Steps wire on '${targetNodeId}': expected a single numeric source.`);
      continue;
    }
    if (toSpec?.kind === "nurbs.loft" && toPin === "curves") {
      const rows = loftInputs.get(targetNodeId) ?? [];
      if (!rows.some(row => row.node === sourceNodeId && row.port === fromPin && row.relayGuid === candidate.relayGuid)) {
        rows.push({node: sourceNodeId, port: fromPin, list: fromType === "CurveList", relayGuid: candidate.relayGuid});
        loftInputs.set(targetNodeId, rows);
      }
      // Even unresolved component output kinds stay wired. The exact
      // evaluator can then refuse the original input, never loft a subset.
      continue;
    }
    // Only the geometry pin on a known curve-preserving transform may
    // bridge a single Curve. The runtime still validates the payload.
    const moveProfile =
      (fromType === "Curve" && toType === "Geometry" && toPin === "geometry" && toSpec?.kind === "transform.move") ||
      (fromType === "Geometry" && toType === "Curve" && fromPin === "geometry" && fromSpec?.kind === "transform.move");
    if (fromType && toType && !moveProfile && !uniformNumericFactor && !cullItem && !pinTypesCompatible(fromType, toType)) {
      // Keep the authored source visible. Dropping an input that needs
      // conversion would otherwise fall back to a guessed value.
      const retained = fromType === "FloatTree" || toSpec?.kind === SCALAR_EXPRESSION || stockCull || toSpec?.kind === "list.move_points" ||
        (targetComponent === GH_WEAVE_GUID && toSpec?.kind === "list.weave") || (targetComponent === GH_SPHERE_GUID && toSpec?.kind === "solid.sphere") ||
        (targetComponent === GH_REVERSE_LIST_GUID && toSpec?.kind === "list.reverse_float") ||
        (targetComponent === GH_DIVIDE_CURVE_GUID && toSpec?.kind === "list.curve_divide") ||
        (GH_UNIT_VECTOR_AXES.has(targetComponent ?? "") && toSpec?.kind === "math.make_vec3") ||
        toSpec?.kind === "list.domain_range" || toSpec?.kind === "math.construct_domain" ||
        toSpec?.kind === "math.deconstruct_domain" || stockAngle || stockTrig || stockFactor;
      warnings.push(
        `${retained ? "Preserved" : "Skipped"} Grasshopper wire ${sourceNodeId}.${fromPin} (${fromType}) -> ${targetNodeId}.${toPin} (${toType}): incompatible pin types.`,
      );
      if (!retained) continue;
    }
    if (fromPin === "gh_divide_parameters" || fromPin === "gh_divide_tangents") {
      warnings.push(`Preserved Grasshopper wire from Divide Curve '${sourceNodeId}'; exact tangent and curve-parameter outputs are not available.`);
    }
    const key = `${sourceNodeId}\0${fromPin}\0${targetNodeId}\0${toPin}\0${candidate.relayGuid ?? ""}`;
    if (toSpec?.kind === SCALAR_EXPRESSION) resolvedExpressionWires.set(candidate, key);
    if (wireKeys.has(key)) continue;
    wireKeys.add(key);
    if (toSpec?.kind === "list.range" && toPin === "count") {
      const range = nodeById.get(targetNodeId)!;
      if (range.params.count_is_steps?.kind !== "Bool") {
        const previous = range.params.count;
        range.params.count = iv(previous?.kind === "Int" ? previous.value - 1 : 4);
        range.params.count_is_steps = bv(true);
      }
    }
    const wire: Wire = {
      id: `gh_wire_${++wireSeq}`,
      from_node: sourceNodeId,
      from_pin: fromPin,
      to_node: targetNodeId,
      to_pin: toPin,
    };
    wires.push(wire);
    if (targetComponent === GH_STOCK_VECTOR_GUID) {
      const state = vectorInputs.get(targetNodeId) ?? { resolved: new Set<string>(), wires: [] };
      state.resolved.add(cleanGuid(candidate.relayGuid ?? sourceKey).toLowerCase());
      state.wires.push(wire);
      vectorInputs.set(targetNodeId, state);
    }
    if (divideDomains2.has(targetNodeId) && !candidate.relayGuid) {
      const addresses = divideDomain2Sources.get(targetNodeId) ?? {};
      addresses[stockDivideDomain2WireKey(wire)] = sourceKey;
      divideDomain2Sources.set(targetNodeId, addresses);
    }
    if (targetComponent === GH_RANGE_GUID && targetObj && targetParam && !candidate.relayGuid &&
        ((toSpec?.kind === "list.domain_range" && toPin === "steps") ||
         (toSpec?.kind === "list.range" && toPin === "count")) &&
        nativeRangeInput(targetParam) === "count" && ghIndexedParam(targetParam) === 1 &&
        hasOneSource(domainInputWires(targetObj, "steps")) && specByKind.has("math.sub")) {
      const expression = rangeStepsSubtractOne(targetParam);
      const [source] = expressionEmbeddedSources(targetParam);
      if (expression !== undefined && source.sourceGuid.toLowerCase() === sourceKey && targetParam.guid) {
        stepsAdapters.set(targetNodeId, {
          wire, expression, sourceGuid: source.sourceGuid, portGuid: targetParam.guid,
        });
      }
    }
    if (stockTrig && targetObj && !stockTrigUsesDegrees(targetObj)) {
      const inputs = radianTrigWires.get(targetNodeId) ?? [];
      inputs.push(wire);
      radianTrigWires.set(targetNodeId, inputs);
    }
    if (stockAngle && targetObj && !stockRotateUsesDegrees(targetObj)) {
      const inputs = radianWires.get(targetNodeId) ?? [];
      inputs.push(wire);
      radianWires.set(targetNodeId, inputs);
    }
  }

  for (const [id, checks] of expressionChecks) {
    const unresolved = checks.find(({param, wires: rows}) => {
      const declared = parseFirstNumber(itemLookup(param.items).get("sourcecount")) ?? 0;
      const archived = expressionEmbeddedSources(param).length;
      const sources = new Set(rows.map(w => resolvedExpressionWires.get(w)));
      return declared > archived || sources.has(undefined) || sources.size > 1;
    });
    if (!unresolved) continue;
    const node = nodeById.get(id)!;
    node.kind = GH_UNMAPPED_KIND;
    node.params.gh_unresolved_live_input = sv(SCALAR_EXPRESSION);
    node.label ??= "Expression";
    kindByNodeId.set(id, GH_UNMAPPED_KIND);
    mappedCount--;
    unmappedCount++;
    warnings.push(`Preserved Grasshopper Expression '${id}' without evaluating unresolved input '${unresolved.param.nickName || unresolved.param.name}'.`);
  }

  const expressionInputs=new Map<string,Wire[]>();
  for(const wire of wires)if(expressionArchives.has(wire.to_node)){
    const rows=expressionInputs.get(wire.to_node)??[];rows.push(wire);expressionInputs.set(wire.to_node,rows);
  }
  for(const [id,{source,expected}] of expressionArchives){
    const node=nodeById.get(id)!;
    const missing:Record<string,string>={};
    for(const [pin,count] of expected){
      const links=(expressionInputs.get(id)??[]).filter(w=>w.to_pin===(pin==="formula"?"expression":pin));
      if(source.missing.has(pin)||links.length<count)
        missing[pin]=JSON.stringify(links.map(w=>[w.from_node,w.from_pin]));
    }
    if(Object.keys(missing).length)node.params.gh_stock_expression_missing=sv(JSON.stringify(missing));
  }

  // Lower one ordered GH section list onto the existing Rust collector.
  // list_a and list_b are read before c0..c11, so chaining preserves order
  // even when a flat list is interleaved with individual section wires.
  let collectorSeq = 0;
  const attachSection = (source: SectionSource, target: string, pin: string) => {
    wireKeys.add(`${source.node}\0${source.port}\0${target}\0${pin}`);
    wires.push({id: `gh_wire_${++wireSeq}`, from_node: source.node, from_pin: source.port, to_node: target, to_pin: pin});
  };
  for (const [target, sources] of loftInputs) {
    let list: SectionSource | undefined;
    for (let i = 0; i < sources.length;) {
      const next = sources[i];
      if (!list && next.list) {
        list = next;
        i++;
        continue;
      }
      let id: string;
      do id = `gh_loft_sections_${++collectorSeq}`; while (usedNodeIds.has(id));
      usedNodeIds.add(id);
      const kind = "list.collect_curves";
      nodes.push({id, kind, label: "Loft Sections", position: [0, 0], params: {}});
      if (list) attachSection(list, id, "list_a");
      if (next.list) {
        attachSection(next, id, "list_b");
        i++;
      } else {
        for (let pin = 0; pin < 12 && i < sources.length && !sources[i].list; pin++)
          attachSection(sources[i++], id, `c${pin}`);
      }
      list = {node: id, port: "curves", list: true};
    }
    if (list) attachSection(list, target, "curves");
  }

  // Keep unresolved archive inputs distinct from resolved links that the user
  // subsequently deletes. The former cannot enable an inactive numeric text.
  const panelWireCounts = new Map<string,number>();
  const materializedPanelOut = new Map<string,number>();
  for (const w of wires) {
    if (stockPanelSources.has(w.to_node))
      panelWireCounts.set(w.to_node,(panelWireCounts.get(w.to_node)??0)+1);
    if (panelOutCounts.has(w.from_node))
      materializedPanelOut.set(w.from_node,(materializedPanelOut.get(w.from_node)??0)+1);
  }
  for (const [id,count] of panelOutCounts)
    if (count > (materializedPanelOut.get(id)??0))
      nodeById.get(id)!.params.gh_panel_unresolved_consumer = bv(true);
  for (const [id,{declared,missing}] of stockPanelSources) {
    const gap = declared - (panelWireCounts.get(id) ?? 0);
    if (gap > 0) {
      const params = nodeById.get(id)!.params;
      params.gh_panel_unresolved_count = iv(gap);
      if (missing.length) params.gh_panel_unresolved_sources = sv(JSON.stringify(missing));
    }
  }

  const feedsMergedNumeric = new Set(wires
    .filter(wire => (authoredNumericSources.get(socketKey(wire.to_node, wire.to_pin))?.size ?? 0) > 1)
    .map(wire => wire.from_node));

  // A complete flat array is editable regardless of downstream support.
  // A single element is only contracted to a scalar when every authored
  // consumer is explicitly scalar; neither absence nor ambiguity suffices.
  const promoted = new Map<string, "value" | "values">();
  const replacedNotices = new Set<number>();
  // Only reinterpret a text Panel when every original consumer is a
  // genuine Boolean pattern socket. One shared source remains one node.
  if (specByKind.has("input.bool_list")) for (const [id, {values, consumers, label, warning}] of booleanPanels) {
    if (!consumers.length || !consumers.every(Boolean)) continue;
    const node = nodeById.get(id)!;
    node.kind = "input.bool_list";
    node.label = label;
    node.params.values = {kind:"BoolList",value:values};
    kindByNodeId.set(id,node.kind);
    promoted.set(id,"values");
    if (warning !== undefined) replacedNotices.add(warning);
    unmappedCount--;
    mappedCount++;
  }
  const panelUsedOutsideExpressions = new Set(wires.filter(w=>w.from_pin==="panel"&&
    kindByNodeId.get(w.to_node)!==SCALAR_EXPRESSION).map(w=>w.from_node));
  const evaluatePanels = new Set(wires.filter(w=>w.from_pin==="panel" && !panelUsedOutsideExpressions.has(w.from_node) &&
    kindByNodeId.get(w.to_node)===SCALAR_EXPRESSION && expressionArchives.get(w.to_node)?.source.flavor==="evaluate")
    .map(w=>w.from_node));
  const expressionSources = new Set(wires.filter(w => kindByNodeId.get(w.to_node) === SCALAR_EXPRESSION)
    .map(w => socketKey(w.from_node, w.from_pin)));
  for (const [id, {values, consumers, panelLabel, warning}] of numberLiterals) {
    if (promoted.has(id)) continue;
    const panel = panelLabel !== undefined;
    const singleton = values.length === 1 && consumers.length > 0 && (!panel || !feedsMergedNumeric.has(id));
    const value = values[0];
    const integer = singleton && consumers.every(type => type === "SeriesCount") &&
      Number.isInteger(value) && value >= 0 && value <= GH_MAX_SERIES_COUNT;
    const scalar = singleton && !(panel && evaluatePanels.has(id)) && consumers.every(type => type === "Float");
    const reverseNumbers = consumers.length > 0 && consumers.every(type => type === "ReverseNumbers") &&
      (!panel || !feedsMergedNumeric.has(id));
    const list = reverseNumbers || (!panel && (values.length !== 1 ||
      (consumers.length > 0 && consumers.every(type => type === "FloatList"))));
    if (!integer && !scalar && !list) {
      // A mixed-consumer panel is still a Panel (for example an Expression
      // and a dynamic Evaluate use the same input in an original GH file).
      // Only this exact scalar consumer may read its unchanged numeric text.
      const node = nodeById.get(id);
      const text = node?.params.user_text;
      if (singleton && node) {
        if (panel && text?.kind === "String" && !/[\r\n]/.test(text.value) &&
            expressionSources.has(socketKey(id, "panel"))) {
          node.params.gh_scalar_expression_panel = bv(true);
        } else if (!panel && expressionSources.has(socketKey(id, "number"))) {
          // Only Expression reads this scalar view. Leave the Number node,
          // full typed GH archive and every other consumer exactly as imported.
          node.params.gh_scalar_expression_number = fv(value);
        }
      }
      continue;
    }
    const kind = integer ? "input.int_literal" : scalar ? "input.float_literal" : "input.float_list";
    const port = integer || scalar ? "value" : "values";
    const literal: PinValue = integer ? iv(value) : scalar ? fv(value) : {kind: "FloatList", value: values};
    if (!specByKind.get(kind)?.outputs.some(pin => pin.id === port && pin.pin_type === literal.kind)) continue;
    const node = nodeById.get(id)!;
    node.kind = kind;
    if (panel) node.label = panelLabel;
    node.params[port] = literal;
    kindByNodeId.set(id, kind);
    promoted.set(id, port);
    if (warning !== undefined) replacedNotices.add(warning);
    unmappedCount--;
    mappedCount++;
  }
  for (let i = warnings.length - 1; i >= 0; i--) {
    if (replacedNotices.has(i)) warnings.splice(i, 1);
  }
  for (const wire of wires) {
    const port = promoted.get(wire.from_node);
    if (!port) continue;
    wire.from_pin = port;
    if (kindByNodeId.get(wire.from_node) === "input.bool_list") continue; // Qualified Boolean sockets above.
    const target = specByKind.get(kindByNodeId.get(wire.to_node) ?? "");
    const pin = target?.inputs.find(pin => pin.id === wire.to_pin);
    const matchedNumericItem = pin && (
      target?.kind === "math.make_vec3" && ["x", "y", "z"].includes(pin.id) ||
      target?.kind === "solid.sphere" && pin.id === "radius" ||
      numericTransformSockets.has(socketKey(wire.to_node, wire.to_pin))
    );
    if (port === "values" && pin && pin.pin_type !== "FloatList" && !matchedNumericItem) {
      warnings.push(`Preserved Grasshopper Number List wire ${wire.from_node}.values -> ${wire.to_node}.${wire.to_pin}: this ${pin.pin_type} input cannot consume the authored list.`);
    }
  }

  const booleanInputs = new Map<string, Wire[]>();
  for (const wire of wires) if (stockBooleans.has(wire.to_node)) {
    const inputs = booleanInputs.get(wire.to_node) ?? [];
    inputs.push(wire); booleanInputs.set(wire.to_node,inputs);
  }
  const readyBooleans: string[] = [];
  const booleanFollowers = new Map<string,string[]>();
  if (specByKind.has(STOCK_BOOLEAN_RELAY)) for (const [id,{archive,expected}] of stockBooleans) {
    const node = nodeById.get(id)!;
    const inputs = booleanInputs.get(id) ?? [];
    if (archive.missing || inputs.length < expected)
      node.params.gh_stock_boolean_missing = sv(stockBooleanWireState(inputs));
    if (!archive.plain || archive.invert === undefined || node.params.gh_stock_boolean_missing || inputs.length > 1) continue;
    const [wire] = inputs;
    if (!wire) {
      if (archive.literal) readyBooleans.push(id);
      continue;
    }
    const upstream = nodeById.get(wire.from_node);
    if (!upstream) continue;
    if (stockBooleans.has(upstream.id) && wire.from_pin === "value") {
      const followers = booleanFollowers.get(upstream.id) ?? [];
      followers.push(id); booleanFollowers.set(upstream.id,followers);
    } else if (upstream.kind !== GH_UNMAPPED_KIND &&
      (upstream.kind !== "input.bool_toggle" || upstream.params.value?.kind === "Bool") &&
      specByKind.get(upstream.kind)?.outputs.some(pin=>pin.id===wire.from_pin && pin.pin_type==="Bool")) {
      readyBooleans.push(id);
    }
  }
  for (const id of readyBooleans) {
    const node = nodeById.get(id)!, {archive} = stockBooleans.get(id)!;
    node.kind = STOCK_BOOLEAN_RELAY; kindByNodeId.set(id,node.kind);
    node.params = {gh_stock_boolean_original:node.params.gh_stock_boolean_original};
    if (archive.literal) node.params.value = bv(archive.literal.value);
    if (archive.invert) node.params.invert = bv(true);
    mappedCount++; unmappedCount--;
    for (const follower of booleanFollowers.get(id) ?? []) readyBooleans.push(follower);
  }
  for (const id of stockBooleans.keys()) if (kindByNodeId.get(id) !== STOCK_BOOLEAN_RELAY)
    warnings.push(`Preserved Grasshopper Boolean parameter '${id}': its original data or source do not resolve to one Boolean.`);

  for (const [id, archive] of stockLists) if (archive.flavor === "vector") {
    const state = vectorInputs.get(id);
    const receipt = stockVectorSourceReceipt(archive, state?.resolved ?? new Set(), state?.wires ?? []);
    if (receipt) nodeById.get(id)!.params.gh_stock_vector_unresolved = sv(receipt);
  }
  for (const [id, addresses] of divideDomain2Sources)
    nodeById.get(id)!.params.gh_stock_divide_domain2_sources = sv(JSON.stringify(addresses));

  const pointWires = new Map<string, Wire[]>();
  for (const w of wires) if (w.to_pin === "vec" && stockPointRelays.has(w.to_node)) {
    const rows = pointWires.get(w.to_node) ?? [];
    rows.push(w); pointWires.set(w.to_node, rows);
  }
  for (const [id, point] of stockPointRelays) {
    const rows = pointWires.get(id) ?? [];
    if (point.missing || rows.length < point.expected)
      nodeById.get(id)!.params.gh_stock_point_missing = sv(stockPointSourceState(rows));
  }

  // A Float declaration alone does not prove that an arbitrary GH producer
  // is scalar (several native nodes also accept vectorized input). Start at
  // actual scalar literal/slider outputs, then follow stock Negative chains.
  const negativeWires = new Map<string, Wire[]>();
  for (const w of wires) if (stockNegative.has(w.to_node)) {
    const rows = negativeWires.get(w.to_node) ?? [];
    rows.push(w); negativeWires.set(w.to_node, rows);
  }
  const scalarSources = new Set([...authoredScalarSliders, ...nodes.filter(n =>
    /^input\.(float|int)_literal$/.test(n.kind) && isNegativeScalar(n.params.value)).map(n => n.id)]);
  const followers = new Map<string, string[]>();
  const ready: string[] = [];
  const lowered = new Set<string>();
  if (specByKind.has("math.mul")) for (const [id, plan] of stockNegative) {
    const node = nodeById.get(id)!;
    const inputs = negativeWires.get(id) ?? [];
    const wire = inputs[0];
    if (plan.missing || inputs.length < plan.count) node.params.gh_stock_negative_missing = sv(negativeSourceState(inputs));
    if (!plan.complete || node.params.gh_stock_negative_missing || inputs.length > 1) continue;
    if (!wire ? isNegativeScalar(plan.literal) : wire.to_pin === "a" && wire.from_pin === "value" && scalarSources.has(wire.from_node)) {
      ready.push(id);
    } else if (wire?.to_pin === "a" && wire.from_pin === "result" && stockNegative.has(wire.from_node)) {
      const list = followers.get(wire.from_node) ?? [];
      list.push(id); followers.set(wire.from_node, list);
    }
  }
  for (const id of ready) {
    const node = nodeById.get(id)!;
    const { literal } = stockNegative.get(id)!;
    node.params = { gh_stock_negative_original: node.params.gh_stock_negative_original, b: fv(-1) };
    if (literal) {
      node.params.a = literal;
      node.params.gh_stock_negative_literal = literal;
    }
    node.kind = "math.mul"; kindByNodeId.set(id, node.kind);
    mappedCount++; unmappedCount--;
    lowered.add(id);
    for (const follower of followers.get(id) ?? []) ready.push(follower);
  }
  for (const id of stockNegative.keys()) if (!lowered.has(id))
    warnings.push(`Preserved Grasshopper Negative '${id}': its original socket does not resolve to one supported scalar.`);

  const pointConsumers = new Map<string,Wire[]>();
  for (const wire of wires) if (stockPointMakers.has(wire.to_node) || stockDeconstructs.has(wire.to_node)) {
    const rows = pointConsumers.get(wire.to_node) ?? [];
    rows.push(wire); pointConsumers.set(wire.to_node,rows);
  }
  // Construct Point may broadcast arrays despite its Vec3 catalog pin. Check
  // that every authored axis really is scalar before using it as a Point.
  for (const [id,expected] of stockPointMakers) {
    const axes = pointConsumers.get(id) ?? [];
    if (axes.length === expected && new Set(axes.map(w=>w.to_pin)).size === axes.length &&
        axes.every(w=>["x","y","z"].includes(w.to_pin) &&
          (w.from_pin==="value" && scalarSources.has(w.from_node) || w.from_pin==="result" && lowered.has(w.from_node))))
      exactStockPointSources.add(id);
  }
  for (const [id, plan] of stockDeconstructs) {
    const node = nodeById.get(id)!;
    const links = pointConsumers.get(id) ?? [];
    if (plan.missing || links.length < plan.expected)
      node.params.gh_stock_deconstruct_point_missing = sv(deconstructPointSourceState(links));
    const wire = links[0];
    const scalar = !wire ? plan.literal?.kind === "Vec3" :
      links.length === 1 && wire.to_pin === "vec" && wire.from_pin === "vec" && exactStockPointSources.has(wire.from_node);
    if (!plan.complete || node.params.gh_stock_deconstruct_point_missing || !scalar || !specByKind.has("math.break_vec3")) {
      warnings.push(`Preserved Grasshopper Deconstruct Point '${id}': the authored Point is not one supported scalar.`);
      continue;
    }
    node.params = {gh_stock_deconstruct_point_original:node.params.gh_stock_deconstruct_point_original,
      ...(plan.literal ? {vec:plan.literal} : {})};
    node.kind = "math.break_vec3"; kindByNodeId.set(id,node.kind); mappedCount++; unmappedCount--;
  }

  const planeInputs = new Map<string,Wire[]>();
  for (const w of wires) if (constructPlanes.has(w.to_node)) {
    const rows = planeInputs.get(w.to_node) ?? [];
    rows.push(w); planeInputs.set(w.to_node,rows);
  }
  for (const [id,plan] of constructPlanes) {
    const inputs = planeInputs.get(id) ?? [];
    const missing = [...plan.expected].flatMap(([pin,expected]) => {
      const links = inputs.filter(w => w.to_pin === pin);
      return plan.missing.has(pin) || links.length < expected ? [[pin,constructPlaneWireState(links)]] : [];
    });
    if (missing.length)
      nodeById.get(id)!.params.gh_stock_construct_plane_missing = sv(JSON.stringify(Object.fromEntries(missing)));
  }

  const areaInputs = new Map<string,Wire[]>();
  for (const w of wires) if (w.to_pin === "geometry" && areaArchives.has(w.to_node)) {
    const rows = areaInputs.get(w.to_node) ?? [];
    rows.push(w); areaInputs.set(w.to_node, rows);
  }
  for (const [id, plan] of areaArchives) {
    const links = areaInputs.get(id) ?? [];
    if (plan.missing || links.length < plan.expected)
      nodeById.get(id)!.params.gh_stock_area_missing = sv(stockAreaWireState(links));
  }

  const rotateInputs=new Map<string,Wire[]>(),rotateOutputs=new Map<string,Wire[]>();
  for (const w of wires) {
    if(stockRotates.has(w.to_node)){
      const rows=rotateInputs.get(w.to_node)??[];rows.push(w);rotateInputs.set(w.to_node,rows);
    }
    if(stockRotates.has(w.from_node)){
      const rows=rotateOutputs.get(w.from_node)??[];rows.push(w);rotateOutputs.set(w.from_node,rows);
    }
  }
  for (const [id,plan] of stockRotates) {
    const node=nodeById.get(id)!;
    const inputs=rotateInputs.get(id)??[], outputs=rotateOutputs.get(id)??[];
    const {archive}=plan;
    const perPin = new Map(ROTATE3D_INPUTS.map(p=>[p,inputs.filter(w=>w.to_pin===p)]));
    const missing=[...new Set([...archive.missing,...[...plan.counts].filter(([p,n])=>
      inputs.filter(w=>w.to_pin===p).length<n).map(([p])=>p)])];
    if(missing.length)node.params.gh_stock_rotate3d_missing=sv(JSON.stringify(Object.fromEntries(missing.map(pin=>
      [pin,rotate3dWireState(inputs.filter(w=>w.to_pin===pin))]))));
    const [g]=perPin.get("geometry")!,[a]=perPin.get("angle")!,[c]=perPin.get("center")!,[x]=perPin.get("axis")!;
    const angle=archive.angle&&rotate3dDegrees(archive.angle.value,archive.angle.unit);
    const scalarAngle=a&&(a.from_pin==="value"&&scalarSources.has(a.from_node)||
      a.from_pin==="result"&&lowered.has(a.from_node)||
      ["x","y","z"].includes(a.from_pin)&&kindByNodeId.get(a.from_node)==="math.break_vec3");
    const scalarPoint=(w:Wire)=>w.from_pin==="vec"&&exactStockPointSources.has(w.from_node);
    const geometry = g&&specByKind.get(kindByNodeId.get(g.from_node)??"")?.outputs.some(p=>p.id===g.from_pin&&p.pin_type==="Geometry");
    const ready=specByKind.has("transform.rotate_axis")&&archive.canonical&&!plan.modified&&!missing.length&&
      [...perPin.values()].every(ws=>ws.length<=1)&&outputs.every(w=>w.from_pin==="geometry")&&
      geometry&&(a?scalarAngle&&archive.angleUnit&&(archive.angleUnit==="degrees"||specByKind.has("math.mul")):angle!==undefined)&&
      (c?scalarPoint(c):!!archive.center)&&(x?scalarPoint(x):!!archive.axis&&Object.values(archive.axis).some(v=>v!==0));
    if(!ready){
      warnings.push(`Preserved Grasshopper Rotate 3D '${id}': original inputs or Transform output are not one supported exact geometry result.`);
      continue;
    }
    node.params={gh_stock_rotate3d_original:node.params.gh_stock_rotate3d_original,
      ...(angle!==undefined?{angle_deg:fv(angle)}:{}),
      ...(archive.center?{origin:{kind:"Vec3",value:archive.center} as PinValue}:{}),
      ...(archive.axis?{axis:{kind:"Vec3",value:archive.axis} as PinValue}:{})};
    node.kind="transform.rotate_axis";kindByNodeId.set(id,node.kind);mappedCount++;unmappedCount--;
    if(c)c.to_pin="origin";
    if(a&&archive.angleUnit==="radians"){
      const base=`stock-rotate3d-units:${id}`;
      let helperId=base,suffix=2;
      while(usedNodeIds.has(helperId))helperId=`${base}:${suffix++}`;
      usedNodeIds.add(helperId);
      nodes.push({id:helperId,kind:"math.mul",label:"Radians → Degrees",position:[node.position[0]-200,node.position[1]],
        params:{b:fv(ROTATE3D_RADIANS_TO_DEGREES)}});
      a.to_node=helperId;a.to_pin="a";
      wires.push({id:`gh_wire_${++wireSeq}`,from_node:helperId,from_pin:"result",to_node:id,to_pin:"angle_deg"});
      node.params.gh_stock_rotate3d_adapter=sv(helperId);
    }else if(a)a.to_pin="angle_deg";
  }

  // Convert only the consuming Angle wire. The native Remap extrapolates
  // linearly, retaining order, repeated values and empty lists.
  let angleAdapterSeq = 0;
  for (const [target, inputs] of radianWires) {
    let id: string;
    do id = `gh_angle_units_${++angleAdapterSeq}`; while (usedNodeIds.has(id));
    usedNodeIds.add(id);
    nodes.push({
      id, kind: "list.remap", label: "Radians → Degrees", position: [0, 0],
      params: { out_max: fv(RAD_TO_DEG) },
    });
    for (const wire of inputs) {
      wire.to_node = id;
      wire.to_pin = "values";
    }
    wires.push({
      id: `gh_angle_value_${angleAdapterSeq}`, from_node: id, from_pin: "values",
      to_node: target, to_pin: "angle_deg",
    });
  }

  // Native Sin/Cos is a scalar degree node. Convert each stock radian
  // socket independently; leave the authored source and its other uses intact.
  for (const [target, inputs] of radianTrigWires) {
    let id: string;
    do id = `gh_trig_angle_${++angleAdapterSeq}`; while (usedNodeIds.has(id));
    usedNodeIds.add(id);
    nodes.push({
      id, kind: "math.mul", label: "Radians → Degrees", position: [0, 0],
      params: { b: fv(RAD_TO_DEG), gh_trig_angle_target: sv(target) },
    });
    for (const wire of inputs) {
      wire.to_node = id;
      wire.to_pin = "a";
    }
    wires.push({
      id: `gh_trig_angle_value_${angleAdapterSeq}`, from_node: id, from_pin: "result",
      to_node: target, to_pin: "angle_deg",
    });
  }

  const liveRemapInputs = new Map<string,number>();
  for (const wire of wires) if (stockRemapWires.has(wire.to_node)) {
    const key=socketKey(wire.to_node,wire.to_pin);
    liveRemapInputs.set(key,(liveRemapInputs.get(key)??0)+1);
  }
  for (const [id,required] of stockRemapWires) {
    if (required.every(pin => liveRemapInputs.get(socketKey(id,pin))===1)) continue;
    const node=nodeById.get(id)!;
    delete node.params.gh_stock_remap;
    node.kind=GH_UNMAPPED_KIND;
    kindByNodeId.set(id,GH_UNMAPPED_KIND);
    mappedCount--;
    unmappedCount++;
    warnings.push(`Preserved Remap Numbers '${id}': a live input was unresolved, so its dormant literal was not used.`);
  }
  lowerStockScalarRemaps(nodes,wires,usedNodeIds);
  // Stock Dispatch is generic. First keep its original graph and only
  // then lower the actual flat point-list + static mask native equivalent.
  const dispatchInputs=new Map<string,Wire[]>(), dispatchOutputs=new Map<string,Wire[]>();
  for(const w of wires){
    if(dispatches.has(w.to_node)){
      const rows=dispatchInputs.get(w.to_node)??[];rows.push(w);dispatchInputs.set(w.to_node,rows);
    }
    if(dispatches.has(w.from_node)){
      const rows=dispatchOutputs.get(w.from_node)??[];rows.push(w);dispatchOutputs.set(w.from_node,rows);
    }
  }
  const dispatchCandidates=new Set<string>();
  for(const [id,{archive,expected}] of dispatches){
    const node=nodeById.get(id)!, inputs=dispatchInputs.get(id)??[];
    const missing=[...expected].flatMap(([pin,n])=>{
      const links=inputs.filter(w=>w.to_pin===pin);
      return archive.missing.has(pin)||links.length<n?[[pin,stockDispatchWireState(links)]]:[];
    });
    if(missing.length)node.params.gh_stock_dispatch_missing=sv(JSON.stringify(Object.fromEntries(missing)));
    if(!missing.length)dispatchCandidates.add(id);
  }
  if(specByKind.has("list.dispatch")){
    // Iterate only the acyclic promoted portion, so a proven point-list
    // Dispatch output can also feed a second compatible stock Dispatch.
    const queue=[...dispatchCandidates];
    for(let index=0;index<queue.length;index++){
      const id=queue[index];
      if(!dispatchCandidates.has(id))continue;
      const {archive}=dispatches.get(id)!;
      const node=nodeById.get(id)!, inputs=dispatchInputs.get(id)??[],outputs=dispatchOutputs.get(id)??[];
      const mask=stockDispatchMask(archive,inputs.some(w=>w.to_pin==="pattern"));
      const list=archive.inputs.get("list");
      if(!list||archive.inputs.size!==2||archive.outputs.size!==2||mask.kind!=="flat"||mask.authored.path!=="{0}"||
        !stockDispatchPlainPort(list)||[...archive.outputs.values()].some(p=>!stockDispatchPlainPort(p))||
        inputs.some(w=>w.to_pin!=="list")||inputs.length>1||
        outputs.some(w=>{
          const target=specByKind.get(kindByNodeId.get(w.to_node)??"");
          const type=target?.inputs.find(p=>p.id===w.to_pin)?.pin_type;
          // Exact List Length accepts point lists despite its scalar-list catalog label.
          const length=target?.kind==="list.length"&&w.to_pin==="values";
          return !["list_a","list_b"].includes(w.from_pin)||!!type&&!length&&!pinTypesCompatible("Vec3List",type);
        }))continue;
      const input=inputs[0];
      const points=input?undefined:stockDispatchStoredPoints(list);
      if(input?specByKind.get(kindByNodeId.get(input.from_node)??"")?.outputs.find(p=>p.id===input.from_pin)?.pin_type!=="Vec3List":!points)continue;
      node.params={gh_stock_dispatch_original:node.params.gh_stock_dispatch_original,
        pattern:sv(mask.effective.map(v=>v?"1":"0").join(",")),...(points?{points:{kind:"Vec3List" as const,value:points}}:{})};
      if(input)input.to_pin="points";
      node.kind="list.dispatch";kindByNodeId.set(id,node.kind);mappedCount++;unmappedCount--;
      dispatchCandidates.delete(id);
      for(const w of outputs)if(dispatchCandidates.has(w.to_node))queue.push(w.to_node);
    }
  }
  for(const id of dispatches.keys())if(kindByNodeId.get(id)===GH_UNMAPPED_KIND)
    warnings.push(`Preserved Grasshopper Dispatch '${id}': the native point-list path does not cover this authored list, pattern or output.`);
  const livePlaneCurveWires=new Map<string,Wire[]>();
  for(const w of wires) if(stockPlaneCurveInputs.has(w.to_node)||stockArcImports.has(w.to_node)) {
    const list=livePlaneCurveWires.get(w.to_node)??[]; list.push(w); livePlaneCurveWires.set(w.to_node,list);
  }
  for(const [id,arc] of stockArcImports){
    const node=nodeById.get(id)!;
    const wires=livePlaneCurveWires.get(id)??[];
    const counts=new Map<string,number>();
    for(const w of wires) counts.set(w.to_pin,(counts.get(w.to_pin)??0)+1);
    const missing = new Set([
      ...arc.missing.filter(pin => !counts.has(pin)),
      ...[...arc.required].filter(([pin,count]) => (counts.get(pin)??0)<count).map(([pin])=>pin),
    ]);
    if(missing.size) node.params.gh_stock_arc_missing_inputs=sv([...missing].join(","));
    if(!arc.archived||node.kind!=="curve.arc_plane") continue;
    // An archived wire is meaningful even when its upstream cannot evaluate.
    // Do not substitute dormant values, but allow a user to restore a valid graph.
    const unresolved = missing.size>0 || wires.some(w=>{
      const sourceKind=kindByNodeId.get(w.from_node)??"";
      const type=specByKind.get(sourceKind)?.outputs.find(p=>p.id===w.from_pin)?.pin_type;
      if(w.to_pin==="plane") return type!=="Plane" || sourceKind==="input.plane";
      if(w.to_pin==="radius") return type!=="Float" && type!=="Int";
      return type!=="Float" && type!=="Int" && type!=="Interval";
    });
    if(unresolved){
      node.kind=GH_UNMAPPED_KIND; kindByNodeId.set(id,node.kind); mappedCount--; unmappedCount++;
      warnings.push(`The stock Arc '${id}' keeps its unresolved archive inputs; no default curve was substituted.`);
      stockPlaneCurveInputs.delete(id);
    }
  }
  for(const [id,required] of stockPlaneCurveInputs){
    const n=nodeById.get(id)!; const inputs=livePlaneCurveWires.get(id)??[];
    const angle=inputs.find(w=>w.to_pin==="gh_arc_angle");
    const angleType=angle&&specByKind.get(kindByNodeId.get(angle.from_node)??"")?.outputs.find(p=>p.id===angle.from_pin)?.pin_type;
    const circle=n.kind==="curve.circle_plane";
    const planeWire=circle&&inputs.find(w=>w.to_pin==="plane");
    const planeSource=planeWire?kindByNodeId.get(planeWire.from_node):undefined;
    const exactPlane=planeWire&&specByKind.get(planeSource??"")?.outputs
      .some(p=>p.id===planeWire.from_pin&&p.pin_type==="Plane");
    // A generic stock Plane record historically rebuilds its roll from a
    // normal. It is not an exact source of a Circle's authored X/Y frame.
    if(required.some(port=>inputs.filter(w=>w.to_pin===port).length!==1)||
       (circle&&planeWire&&(!exactPlane||planeSource==="input.plane"))||
       (angle&&angleType!=="Interval"&&angleType!=="Float"&&angleType!=="Int")){
      n.kind=GH_UNMAPPED_KIND; kindByNodeId.set(id,n.kind); mappedCount--; unmappedCount++;
      warnings.push(`The stock ${circle?"Circle":"Arc"} '${id}' keeps its unresolved live inputs; its inactive default was not used.`);
    } else if(angle) n.params.gh_stock_arc_mode=sv(angleType==="Interval"?"domain":"scalar");
  }
  lowerStockArcs(nodes,wires,usedNodeIds);

  // A genuine display-only Panel with a single resolved data source can
  // now show live native values. Preserve the entire stock archive/text;
  // mixed consumers, multiple sources and unresolved data stay opaque.
  if(specByKind.has(DATA_PANEL_KIND)) {
    const incomingPanels=new Map<string,Wire[]>(),outgoingPanels=new Set<string>();
    for(const wire of wires){
      if(stockPanelSources.has(wire.to_node)){
        const list=incomingPanels.get(wire.to_node)??[];list.push(wire);incomingPanels.set(wire.to_node,list);
      }
      if(stockPanelSources.has(wire.from_node))outgoingPanels.add(wire.from_node);
    }
    for(const [id,{declared,missing}] of stockPanelSources){
      const node=nodeById.get(id)!,links=incomingPanels.get(id)??[];
      if(node.kind!==GH_UNMAPPED_KIND||declared!==1||missing.length||links.length!==1||outgoingPanels.has(id)
        ||(panelOutCounts.get(id)??0)>0||node.params.gh_panel_unresolved_count||node.params.gh_panel_unresolved_consumer)continue;
      const wire=links[0],source=specByKind.get(kindByNodeId.get(wire.from_node)??"")?.outputs.find(p=>p.id===wire.from_pin);
      if(!supportsDataPanelType(source?.pin_type))continue;
      node.kind=DATA_PANEL_KIND;kindByNodeId.set(id,node.kind);wire.to_pin="panel";mappedCount++;unmappedCount--;
      const warning=stockPanelWarnings.get(id),i=warning===undefined?-1:warnings.indexOf(warning);
      if(i>=0)warnings.splice(i,1);
    }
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
  const consumed = new Set(wires.map(wire => wire.from_node));
  // Terminal-only opaque Curve/Surface containers keep authored edges, but must not
  // swallow native preview of their already-supported immediate inputs.
  const terminalOpaquePreview = new Set(nodes.filter(node => {
    const marker = node.params.gh_opaque_curve_source ?? node.params.gh_opaque_surface_source;
    return marker?.kind === "Bool" && marker.value && !consumed.has(node.id);
  }).map(node => node.id));
  const usedAsSource = new Set(wires.filter(wire => !terminalOpaquePreview.has(wire.to_node)).map(wire => wire.from_node));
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
      position: [minX - 320, minY],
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

  // TOMO wires have no reroute geometry. Keep the routing labels and their
  // authored anchors as compact, saveable notes, never fake executable nodes.
  const commentGroups: GhImportCommentGroup[] = componentObjects
    .filter(obj => relayRoots.has(obj.instanceGuid.toLowerCase()))
    .map(obj => {
      const label = obj.nickName.trim() || "Relay";
      return {
        id: `gh_relay_${obj.instanceGuid}`,
        label,
        nodeIds: [],
        x: obj.bounds?.x ?? 48,
        y: obj.bounds?.y ?? 48,
        width: Math.min(208, Math.max(80, 7 * label.length + 46)),
        height: 24,
        color: "#92a6b8",
      };
    });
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
    let labelText =
      getNamedValue(obj.lookup, ["Name", "GroupName", "Label", "Text", "Content"]) ??
      obj.name ??
      "Group";
    // Native GH_Group/Scribble objects carry a generic Name ("Group" /
    // "Scribble") with the real title in NickName.
    if (/^(group|scribble)$/i.test(labelText.trim())) {
      const nick = getNamedValue(obj.lookup, ["NickName", "Nickname"]);
      if (nick && normKey(nick) !== normKey(labelText)) labelText = nick;
    }
    // Scribbles are standalone notes: their Text item is the content
    // (Name/NickName are both just "Scribble" in native files).
    const isScribble = [obj.name, obj.nickName, obj.typeName, lastTypeSegment(obj.typeName)].some(
      (c) => normKey(c) === "scribble" || normKey(c) === "ghscribble",
    );
    if (isScribble) {
      const text = getNamedValue(obj.lookup, ["Text", "Content"]);
      const firstLine = text?.split(/\r?\n/).map((s) => s.trim()).find(Boolean);
      if (firstLine) labelText = firstLine.length > 120 ? `${firstLine.slice(0, 120)}…` : firstLine;
    }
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
    // A positioned group's margins are authored layout too. A pivot alone
    // has no size, and a group with auto-placed members needs a fresh box.
    if (obj.bounds?.explicitSize && memberNodes.every(n => bounded.has(n.id))) {
      ({ x, y, width, height } = obj.bounds);
    } else if (memberNodes.length > 0) {
      const padding = 16;
      const header = 28;
      x = Math.min(...memberNodes.map((n) => n.position[0])) - padding;
      y = Math.min(...memberNodes.map((n) => n.position[1])) - padding - header;
      const right = Math.max(...memberNodes.map((n) => n.position[0] + GH_NODE_WIDTH)) + padding;
      const bottom =
        Math.max(...memberNodes.map((n) => n.position[1] + heightOf(n))) + padding;
      width = right - x;
      height = bottom - y;
    } else if (obj.bounds) {
      // Standalone notes (Scribbles) and member-less groups carry their
      // real placement in the file's Bounds item; use it as-is.
      x = obj.bounds.x;
      y = obj.bounds.y;
      width = obj.bounds.width;
      height = obj.bounds.height;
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

  // Materialize only after the original graph layout and automatic output
  // wiring: the imported scalar adapter must not move unrelated authored
  // nodes or change their wire identities. Split only the consuming route.
  for (const [target, { wire, expression, sourceGuid, portGuid }] of stepsAdapters) {
    const source = nodeById.get(wire.from_node);
    const sourceType = source && specByKind.get(source.kind)?.outputs.find(pin => pin.id === wire.from_pin)?.pin_type;
    if (!source || (sourceType !== "Int" && sourceType !== "Float") ||
        wires.filter(other => other.to_node === target && other.to_pin === wire.to_pin).length !== 1) continue;
    const base = `gh_range_steps:${target}`;
    let id = base, suffix = 2;
    while (usedNodeIds.has(id)) id = `${base}:${suffix++}`;
    usedNodeIds.add(id);
    const toPin = wire.to_pin;
    const targetNode = nodeById.get(target)!;
    const adapter: NodeInstance = {
      id, kind: "math.sub", label: "Range Steps: x − 1", position: [targetNode.position[0] - GH_NODE_WIDTH - 32, targetNode.position[1]],
      params: {
        b: fv(1),
        gh_range_steps_socket: sv(JSON.stringify({
          expression, sourceGuid, portGuid, target, toPin,
          fromNode: source.id, fromPin: wire.from_pin, fromKind: source.kind,
        })),
      },
    };
    // Keep the adapter near its consuming socket without shifting any
    // original node. Walk overlapping horizontal lanes in Y order.
    const [x] = adapter.position;
    const adapterHeight = heightOf(adapter);
    const blockers = nodes.filter(n => n.position[0] < x + GH_NODE_WIDTH + 24 &&
      n.position[0] + GH_NODE_WIDTH + 24 > x).sort((a,b) => a.position[1] - b.position[1]);
    for (const n of blockers) {
      const top = n.position[1] - 24;
      const bottom = n.position[1] + heightOf(n) + 24;
      if (adapter.position[1] < bottom && adapter.position[1] + adapterHeight > top) adapter.position[1] = bottom;
    }
    nodes.push(adapter);
    wire.to_node = id;
    wire.to_pin = "a";
    wires.push({ id: `gh_wire_${++wireSeq}`, from_node: id, from_pin: "result", to_node: target, to_pin: toPin });
  }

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

/** Hard cap on decompressed .gh size (zip-bomb guard for inflateRaw). */
export const GH_MAX_DECOMPRESSED_BYTES = 128 * 1024 * 1024;

function inflateRaw(
  data: Uint8Array,
  maxOutputBytes: number = GH_MAX_DECOMPRESSED_BYTES,
): Uint8Array {
  const reader = new BitReader(data);
  const out: number[] = [];
  const ensureWithinBound = () => {
    if (out.length > maxOutputBytes) {
      throw new Error(
        `DEFLATE output exceeds size bound (${maxOutputBytes} bytes)`,
      );
    }
  };
  let finalBlock = false;
  while (!finalBlock) {
    finalBlock = reader.readBits(1) === 1;
    const blockType = reader.readBits(2);
    if (blockType === 0) {
      reader.alignToByte();
      const len = reader.readBits(16);
      void reader.readBits(16); // NLEN
      if (out.length + len > maxOutputBytes) ensureWithinBound();
      for (let i = 0; i < len; i++) out.push(reader.readByteAligned());
      ensureWithinBound();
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
        if ((out.length & 0xffff) === 0) ensureWithinBound();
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
      if (out.length + length > maxOutputBytes) {
        throw new Error(
          `DEFLATE output exceeds size bound (${maxOutputBytes} bytes)`,
        );
      }
      const copyStart = out.length - distance;
      for (let i = 0; i < length; i++) out.push(out[copyStart + i]);
    }
  }
  ensureWithinBound();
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

async function tryDecompressionStream(
  bytes: Uint8Array,
  format: string = "gzip",
): Promise<Uint8Array | null> {
  const globalRecord = globalThis as unknown as Record<string, unknown>;
  const DS = globalRecord["DecompressionStream"] as
    | (new (format: string) => unknown)
    | undefined;
  if (!DS || typeof Blob === "undefined") return null;
  try {
    const blob = new Blob([bytes as BlobPart]);
    if (!blob.stream) return null;
    const stream = blob.stream().pipeThrough(
      new DS(format) as unknown as TransformStream<BlobPart, BlobPart>,
    ) as unknown as ReadableStream<Uint8Array>;
    const reader = stream.getReader();
    const chunks: Uint8Array[] = [];
    let total = 0;
    for (;;) {
      const { done, value } = await reader.read();
      if (done) break;
      if (!value) continue;
      total += value.byteLength;
      // Same size bound as the pure-JS inflater; aborting here makes the
      // caller fall back to inflateRaw, which reports the bound error.
      if (total > GH_MAX_DECOMPRESSED_BYTES) return null;
      chunks.push(value);
    }
    const out = new Uint8Array(total);
    let offset = 0;
    for (const chunk of chunks) {
      out.set(chunk, offset);
      offset += chunk.byteLength;
    }
    return out;
  } catch {
    return null;
  }
}

/** Async gzip decoder: DecompressionStream where available, pure-JS fallback. */
export async function decompressGzip(bytes: Uint8Array): Promise<Uint8Array> {
  if (bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b) {
    const viaStream = await tryDecompressionStream(bytes, "gzip");
    if (viaStream) return viaStream;
  }
  return decompressGzipSync(bytes);
}

/** Synchronous raw-DEFLATE decoder (native .gh), with the same size bound. */
export function decompressDeflateRawSync(bytes: Uint8Array): Uint8Array {
  return inflateRaw(bytes);
}

function isGzip(bytes: Uint8Array): boolean {
  return bytes.length >= 2 && bytes[0] === 0x1f && bytes[1] === 0x8b;
}

/* ------------------------------------------------------------------ */
/* Binary GH_Archive chunk parser (.gh after decompression)            */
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
  get remaining(): number {
    return this.bytes.length - this.pos;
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
  i64(): bigint {
    const v = this.view.getBigInt64(this.pos, true);
    this.pos += 8;
    return v;
  }
  u64(): bigint {
    const v = this.view.getBigUint64(this.pos, true);
    this.pos += 8;
    return v;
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
    // .NET 7-bit encoded Int32: at most 5 bytes, terminated within those
    // 5 bytes, and the 5th byte may only carry value bits 28..30
    // (<= 0x07, so its continuation bit is clear). Reject anything else
    // *before* shifting it in: JS bitwise operators are signed 32-bit
    // and shift counts wrap modulo 32, so an oversized encoding could
    // otherwise wrap around to a small or negative length.
    let length = 0;
    for (let i = 0; i < 5; i++) {
      if (this.pos >= this.bytes.length) {
        throw new Error("Invalid 7-bit string length in GH chunk");
      }
      const b = this.byte();
      if (i === 4 && b > 0x07) {
        throw new Error("Invalid 7-bit string length in GH chunk");
      }
      length |= (b & 0x7f) << (i * 7);
      if ((b & 0x80) === 0) {
        if (length < 0 || length > this.remaining) {
          throw new Error("Invalid 7-bit string length in GH chunk");
        }
        const raw = this.bytesOut(length);
        return new TextDecoder("utf-8").decode(raw);
      }
    }
    // Continuation bit still set after 5 bytes (defensive; the
    // fifth-byte check above already rejects that case).
    throw new Error("Invalid 7-bit string length in GH chunk");
  }
  guid(): string {
    return formatGuidBytes(this.bytesOut(16));
  }
}

/** Native GH_IO type codes verified against Rhino 9 .gh tutorials. */
type BinItemMode = "native" | "legacy";

function readDecimalValue(reader: BinReader): string {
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

function readBufferValue(reader: BinReader): string {
  const len = reader.i32();
  if (len < 0 || len > reader.remaining) {
    throw new Error("Invalid buffer length in GH chunk");
  }
  reader.bytesOut(len);
  return `[buffer:${len}]`;
}

function f64List(reader: BinReader, count: number): string {
  return Array.from({ length: count }, () => String(reader.f64())).join(",");
}
function f32List(reader: BinReader, count: number): string {
  return Array.from({ length: count }, () => String(reader.f32())).join(",");
}
function i32List(reader: BinReader, count: number): string {
  return Array.from({ length: count }, () => String(reader.i32())).join(",");
}

/**
 * Native GH_IO item types (Rhino 9 tutorials, walked to EOF in all 8):
 * 1 bool(1B), 2 byte(1B), 3 int32, 4 int64, 5 float32, 6 float64,
 * 7 decimal(16B), 8 datetime(int64 ticks), 9 guid(16B), 10 string(7-bit),
 * 20 buffer(i32 len), 30 Point(2xi32), 31 PointF(2xf32), 32 Size(2xi32),
 * 33 SizeF(2xf32), 34 Rectangle(4xi32), 35 RectangleF(4xf32),
 * 36 Colour(ARGB u32), 37 buffer(i32 len; thumbnails/images),
 * 50 Point2D, 51 Point3D, 52 Point4D (2/3/4xf64);
 * 60 Interval1D and 61 Interval2D (2/4xf64);
 * 70 Line and 71 BoundingBox (6xf64); 72 Plane (9xf64: origin, X axis, Y axis);
 * 80 Version (3xi32). These are GH_IO.Types.GH_Types, not RhinoCommon
 * float/double pairs. A wrong width shifts every following item and chunk.
 * https://developer.rhino3d.com/api/gh1/type/gh-io.types.gh-types/
 */
function readBinItemValueNative(reader: BinReader, type: number): string {
  switch (type) {
    case 1:
      return reader.byte() !== 0 ? "True" : "False";
    case 2:
      return String(reader.byte());
    case 3:
      return String(reader.i32());
    case 4:
      return String(reader.i64());
    case 5:
      return String(reader.f32());
    case 6:
      return String(reader.f64());
    case 7:
      return readDecimalValue(reader);
    case 8:
      return String(reader.i64());
    case 9:
      return reader.guid();
    case 10:
      return reader.string7();
    case 20:
    case 37:
      return readBufferValue(reader);
    case 30:
    case 32:
      return i32List(reader, 2);
    case 31:
    case 33:
      return f32List(reader, 2);
    case 34:
      return i32List(reader, 4);
    case 35:
      return f32List(reader, 4);
    case 36: {
      const v = reader.u32(); // ARGB, little-endian
      return `#${v.toString(16).padStart(8, "0")}`;
    }
    case 50:
    case 60:
      return f64List(reader, 2);
    case 51:
      return Array.from({length:3}, () => {
        const value = reader.f64();
        return Object.is(value,-0) ? "-0" : String(value);
      }).join(",");
    case 52:
    case 61:
      return f64List(reader, 4);
    case 70:
    case 71:
      return f64List(reader, 6);
    case 72:
      return f64List(reader, 9);
    case 80:
      return `${reader.i32()}.${reader.i32()}.${reader.i32()}`;
    default:
      throw new Error(`Unsupported GH chunk item type ${type}`);
  }
}

/**
 * Original (pre-native) type-code guesses, kept only so the synthetic
 * binary fixtures in the existing test suite still parse. Colliding
 * codes (e.g. 10 = double here vs string natively) are disambiguated by
 * sniffBinMode: native files start with a Root chunk / type-80 version
 * item, synthetic fixtures do not.
 */
function readBinItemValueLegacy(reader: BinReader, type: number): string {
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
    case 11:
      return readDecimalValue(reader);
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
    case 20:
      return readBufferValue(reader);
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

function readBinItemValue(reader: BinReader, type: number, mode: BinItemMode): string {
  return mode === "native"
    ? readBinItemValueNative(reader, type)
    : readBinItemValueLegacy(reader, type);
}

function parseBinChunks(reader: BinReader, mode: BinItemMode): BinChunk[] {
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
      const text = readBinItemValue(reader, itemType, mode);
      items.push({ name: itemName, index: itemIndex, type: itemType, text });
    }
    const subChunks = parseBinChunksLimited(reader, chunkCount, mode);
    chunks.push({ name, index, items, chunks: subChunks });
  }
  return chunks;
}

function parseBinChunksLimited(reader: BinReader, count: number, mode: BinItemMode): BinChunk[] {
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
      items.push({ name: itemName, index: itemIndex, type: itemType, text: readBinItemValue(reader, itemType, mode) });
    }
    const subChunks = parseBinChunksLimited(reader, chunkCount, mode);
    chunks.push({ name, index, items, chunks: subChunks });
  }
  return chunks;
}

/**
 * Decide which type-code table a binary payload uses. Native files open
 * with a "Root" chunk whose first item is ArchiveVersion (type 80);
 * synthetic legacy fixtures open directly with DefinitionObjects.
 */
function sniffBinMode(bytes: Uint8Array): BinItemMode {
  try {
    const reader = new BinReader(bytes);
    const rootName = reader.string7();
    if (rootName.toLowerCase() === "root") return "native";
    reader.i32(); // index
    const itemCount = reader.i32();
    if (itemCount > 0 && itemCount <= 100000) {
      reader.string7(); // first item name
      reader.i32(); // first item index
      if (reader.i32() === 80) return "native";
    }
  } catch {
    // fall through to legacy; the real parse will surface a wrapped error
  }
  return "legacy";
}

/** True when bytes start with a plausible binary chunk header. */
function looksLikeBinChunks(bytes: Uint8Array): boolean {
  try {
    const reader = new BinReader(bytes);
    const name = reader.string7();
    if (!name || name.length > 64 || !/^[\x20-\x7E]+$/.test(name)) return false;
    const index = reader.i32();
    const itemCount = reader.i32();
    const chunkCount = reader.i32();
    return (
      index >= -1 &&
      itemCount >= 0 && itemCount <= 100000 &&
      chunkCount >= 0 && chunkCount <= 100000
    );
  } catch {
    return false;
  }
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

/** Parse a `.ghx` XML string into an TOMO3D blueprint graph. */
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
 * Parse `.gh` bytes: gunzips gzip payloads, raw-inflates native
 * Grasshopper files (raw DEFLATE, no gzip header — see Rhino 9
 * tutorials), then handles either an XML payload (some exporters) or
 * the binary GH_Archive chunk tree. Uncompressed XML and uncompressed
 * chunk trees are passed through unchanged.
 */
export async function parseGhBytes(
  bytes: Uint8Array,
  options?: GhImportOptions,
): Promise<GhImportResult> {
  if (!bytes || bytes.length === 0) throw new Error("parseGhBytes: empty .gh data");
  const gzipped = isGzip(bytes);
  let decompressed: Uint8Array;
  if (gzipped) {
    decompressed = await decompressGzip(bytes);
  } else if (looksLikeXml(bytes) || looksLikeBinChunks(bytes)) {
    decompressed = bytes;
  } else {
    const viaStream = await tryDecompressionStream(bytes, "deflate-raw");
    if (viaStream && (looksLikeXml(viaStream) || looksLikeBinChunks(viaStream))) {
      decompressed = viaStream;
    } else {
      try {
        decompressed = inflateRaw(bytes);
      } catch {
        // Let the binary-chunk parser produce the wrapped error below.
        decompressed = bytes;
      }
    }
  }
  return buildGhImportResult(decompressed, options, gzipped ? "gh-gzip-xml" : "gh-binary");
}

/** Synchronous variant of {@link parseGhBytes} (pure-JS inflate). */
export function parseGhBytesSync(
  bytes: Uint8Array,
  options?: GhImportOptions,
): GhImportResult {
  if (!bytes || bytes.length === 0) throw new Error("parseGhBytes: empty .gh data");
  const gzipped = isGzip(bytes);
  let decompressed: Uint8Array;
  if (gzipped) {
    decompressed = decompressGzipSync(bytes);
  } else if (looksLikeXml(bytes) || looksLikeBinChunks(bytes)) {
    decompressed = bytes;
  } else {
    try {
      decompressed = inflateRaw(bytes);
    } catch {
      // Let the binary-chunk parser produce the wrapped error below.
      decompressed = bytes;
    }
  }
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
  const mode = sniffBinMode(decompressed);
  let chunks: BinChunk[];
  try {
    chunks = parseBinChunks(new BinReader(decompressed), mode);
  } catch (err) {
    // Retry with the other type-code table before giving up; the
    // primary-mode error is the one reported if both fail.
    try {
      chunks = parseBinChunks(
        new BinReader(decompressed),
        mode === "native" ? "legacy" : "native",
      );
    } catch {
      throw new Error(
        `parseGhBytes: could not parse binary GH_Archive (${err instanceof Error ? err.message : String(err)})`,
      );
    }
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
