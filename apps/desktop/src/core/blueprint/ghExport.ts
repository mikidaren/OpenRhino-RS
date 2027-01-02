import { readStockDivideDomain2, stockDivideDomain2Instance, stockDivideDomain2PortGuid, stockDivideDomain2Source, stockDivideDomain2Xml } from "./ghStockDivideDomain2Archive";
import { readStockListArchive, stockListArchiveXml, stockListInstanceGuid, stockListPortGuid, stockVectorSources } from "./ghStockListArchive";
import { readBooleanToggleArchive, readStockBooleanArchive, STOCK_BOOLEAN_RELAY, stockBooleanArchiveXml, stockBooleanWireState } from "./ghStockBooleanArchive";
import { readStockDispatchArchive, stockDispatchArchiveXml, stockDispatchEditedMask, stockDispatchMask, stockDispatchStoredPoints, stockDispatchWireState } from "./ghStockDispatchArchive";
import { readStockConstructPlaneArchive, stockConstructPlaneXml, constructPlaneWireState } from "./ghStockConstructPlaneArchive";
import { readStockAreaArchive, stockAreaArchiveXml, stockAreaWireState } from "./ghStockAreaArchive";
import { readStockExpressionArchive, stockExpressionArchiveXml } from "./ghStockExpressionArchive";
import { foldStockRotate3D, readStockRotate3DArchive, stockRotate3DXml, rotate3dEdits, rotate3dWireState, STOCK_ROTATE3D_EXPORT } from "./ghStockRotate3DArchive";
import { readStockDeconstructPoint, stockDeconstructPointXml, deconstructPointSourceState } from "./ghStockDeconstructPoint";
import { readStockPointArchive, stockPointArchiveXml, stockPointCoordinate, stockPointSourceState } from "./ghStockPointArchive";
import { stockNegativeExport, stockNegativeXml } from "./ghStockNegative";
import { readStockGraphMapperArchive, stockGraphMapperXml } from "./ghStockGraphMapperArchive";
import { readStockArcArchive, stockArcArchiveXml, stockArcMissingInputs } from "./ghStockArcArchive";
import { readStockPanelArchive, stockPanelXml, freshStockPanelArchive, GH_PANEL_GUID } from "./ghStockPanelArchive";
import { GH_CIRCLE_PLANE_GUID, STOCK_CIRCLE_EXPORT, projectStockCircles } from "./ghStockCircle";
import { GH_CIRCLE_CNR_GUID, readStockCircleCnr, stockCircleCnrPortGuid, stockCircleCnrXml } from "./ghStockCircleCnrArchive";
import { GH_ARC_GUID, STOCK_ARC_EXPORT, foldStockArcs } from "./ghStockArc";
import { GH_REMAP_GUID, STOCK_REMAP_EXPORT, foldStockScalarRemaps } from "./ghStockScalarRemap";
import { readStockStreamArchive, stockStreamXml } from "./ghStockStreamArchive";
import { readStockTreeArchive, stockTreeXml } from "./ghStockTreeArchive";
import { GH_LIST_ITEM_GUID, GH_LIST_ITEM_ORIGINAL, listItemPin, listItemPortXml, readListItemParameterData } from "./ghListItemArchive";
import type { BlueprintGraph, NodeInstance, PinValue, Wire } from "../../types/blueprint";

export interface GhxExportResult {
  xml: string;
  nodeCount: number;
  wireCount: number;
  mappedCount: number;
  filename: string;
}

// ---------------------------------------------------------------------------
// Deterministic GUIDs (FNV-1a hash + mulberry32 PRNG, no Math.random())
// ---------------------------------------------------------------------------

function hash32(text: string, seed: number): number {
  let hash = seed >>> 0;
  for (let i = 0; i < text.length; i += 1) {
    hash ^= text.charCodeAt(i);
    hash = Math.imul(hash, 0x01000193) >>> 0;
  }
  return hash >>> 0;
}

function mulberry32(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (state + 0x6d2b79f5) >>> 0;
    let t = state;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

function deterministicGuid(seedText: string): string {
  const random = mulberry32(hash32(seedText, 0x811c9dc5));
  const bytes: number[] = [];
  for (let i = 0; i < 16; i += 1) bytes.push(Math.floor(random() * 256));
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = bytes.map((byte) => byte.toString(16).padStart(2, "0")).join("");
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

function paramGuid(wireId: string, side: "in" | "out"): string {
  return deterministicGuid(`wire:${wireId}:${side}`);
}

// ---------------------------------------------------------------------------
// Component mapping
// ---------------------------------------------------------------------------

function ghComponent(name: string, nickname: string): { name: string; nickname: string; guid: string } {
  return { name, nickname, guid: deterministicGuid(`gh-component:${name}`) };
}

const GH_NUMBER = { name: "Number", nickname: "Num", guid: "3e8ca6be-fda8-4aaf-b5c0-3c54c8bb7312" };
// Stock Pt is a standalone parameter, not the three-input Point component.
const GH_POINT = { name: "Point", nickname: "Pt", guid: "fbac3e32-f100-4292-8692-77240a42fd1a" };
const isNumberParameter = (kind: string) => kind === "input.float_literal" || kind === "input.float_list" || kind === "input.float_tree";
const GH_SLIDER = { name: "Number Slider", nickname: "Slider", guid: "57da07bd-ecab-415d-9d86-af36d7073abc" };
const isSliderParameter = (kind: string) => kind === "input.float_slider" || kind === "input.int_slider";

// Stock port names and order from GH_IO's Construct/Deconstruct Domain
// and Range records. Each component output owns one GUID, also on fan-out.
type StockPort = readonly [pin: string, name: string, nickname: string, access?: number];
type StockPorts = { inputs: readonly StockPort[]; outputs: readonly StockPort[] };
const DOMAIN_PORTS = new Map<string, StockPorts>([
  [STOCK_REMAP_EXPORT, {
    inputs: [["value","Value","V"],["source_domain","Source","S"],["target_domain","Target","T"]],
    outputs: [["result","Mapped","R"],["clipped","Clipped","C"]],
  }],
  ["math.construct_domain", {
    inputs: [["start", "Domain start", "A"], ["end", "Domain end", "B"]],
    outputs: [["domain", "Domain", "I"]],
  }],
  ["math.deconstruct_domain", {
    inputs: [["domain", "Domain", "I"]],
    outputs: [["start", "Start", "S"], ["end", "End", "E"]],
  }],
  ["list.domain_range", {
    inputs: [["domain", "Domain", "D"], ["steps", "Steps", "N"]],
    outputs: [["values", "Range", "R", 1]],
  }],
]);

// Stock Series signature from McNeel's Sloped Roof GH archive.
const GH_SERIES = { name: "Series", nickname: "Series", guid: "e64c5fb1-845c-4ab1-8911-5f338516ba67" };
const STOCK_TRIG = {
  sin: { name: "Sine", nickname: "Sin", guid: "7663efbb-d9b8-4c6a-a0da-c3750a7bbe77" },
  cos: { name: "Cosine", nickname: "Cos", guid: "d2d2a900-780c-4d58-9a35-1f9d8d35df6f" },
};
type TrigExport = { pin: keyof typeof STOCK_TRIG; degrees: boolean };
function trigPorts(trig: TrigExport): StockPorts {
  return { inputs: [["angle_deg", "Value", "x"]], outputs: [[trig.pin, "Result", "y"]] };
}

const SERIES_PORTS: StockPorts = {
  inputs: [["start", "Start", "S"], ["step", "Step", "N"], ["count", "Count", "C"]],
  outputs: [["values", "Series", "S", 1]],
};
const SERIES_DEFAULTS: Record<string, PinValue> = {
  start: { kind: "Float", value: 0 },
  step: { kind: "Float", value: 1 },
  count: { kind: "Int", value: 5 },
};

const CONSTRUCT_POINT = { name: "Construct Point", nickname: "Pt", guid: "3581f42a-9592-4549-bd6b-1c0fc39d067b" };
const POINT_AXES = ["x", "y", "z"] as const;
const POINT_PORTS: StockPorts = {
  inputs: [["x", "X coordinate", "X"], ["y", "Y coordinate", "Y"], ["z", "Z coordinate", "Z"]],
  outputs: [["vec", "Point", "Pt"]],
};
// Stock Line (two points) and Circle CNR (center, normal, radius) from
// the Grasshopper Primer archives. The TOMO3D Circle has a fixed XY plane.
const CURVE_PORTS = new Map<string, StockPorts>([
  ["curve.line", {
    inputs: [["start", "Start Point", "A"], ["end", "End Point", "B"]],
    outputs: [["curve", "Line", "L"]],
  }],
  ["curve.circle", {
    inputs: [["center", "Center", "C"], ["normal", "Normal", "N"], ["radius", "Radius", "R"]],
    outputs: [["curve", "Circle", "C"]],
  }],
]);

CURVE_PORTS.set(STOCK_ARC_EXPORT,{
  inputs:[["plane","Plane","P"],["radius","Radius","R"],["gh_arc_angle","Angle","A"]],
  outputs:[["curve","Arc","A"],["gh_arc_length","Length","L"]],
});

CURVE_PORTS.set(STOCK_CIRCLE_EXPORT,{
  inputs:[["plane","Plane","P"],["radius","Radius","R"]], outputs:[["curve","Circle","C"]],
});

const GH_PIPE = { name: "Pipe", nickname: "Pipe", guid: "c277f778-6fdf-4890-8f78-347efb23c406" };
const PIPE_PORTS: StockPorts = {
  inputs: [["curve", "Curve", "C"], ["radius", "Radius", "R"], ["caps", "Caps", "E"]],
  outputs: [["geometry", "Pipe", "P"]],
};

const GH_LOFT = { name: "Loft", nickname: "Loft", guid: "a7a41d0a-2188-4f7a-82cc-1a2c4e4ec850" };
const LOFT_PORTS: StockPorts = {
  inputs: [["curves", "Curves", "C"], ["options", "Options", "O"]],
  outputs: [["geometry", "Loft", "L"]],
};
type LoftMode = 0 | 5; // Rhino LoftType.Normal (chord length) or Uniform.

// These operations have fixed A/B sockets in the stock GH_IO archives.
const BINARY_ARITHMETIC = new Map([
  ["math.sub", { name: "Subtraction", nickname: "A-B", guid: "2c56ab33-c7cc-4129-886c-d5856b714010" }],
  ["math.mul", { name: "Multiplication", nickname: "A×B", guid: "b8963bb1-aa57-476e-a20e-ed6cf635a49c" }],
  ["math.div", { name: "Division", nickname: "A/B", guid: "9c85271f-89fa-4e9f-9f4a-d75802120ccc" }],
  ["math.pow", { name: "Power", nickname: "Pow", guid: "78fed580-851b-46fe-af2f-6519a9d378e0" }],
]);
const isBinaryArithmetic = (kind: string) => BINARY_ARITHMETIC.has(kind);
const ARITHMETIC_PORTS: StockPorts = {
  inputs: [["a", "A", "A"], ["b", "B", "B"]],
  outputs: [["result", "Result", "R"]],
};
// Keep the stock A/B socket names and order. Descriptive nicknames also
// let the existing reader recognize live Number sources by their real pins.
const POWER_PORTS: StockPorts = {
  inputs: [["base", "A", "Base"], ["exp", "B", "Exponent"]],
  outputs: ARITHMETIC_PORTS.outputs,
};
const stockPortsFor = (kind: string) =>
  kind === "solid.pipe" ? PIPE_PORTS : kind === "math.pow" ? POWER_PORTS
    : kind === "list.series" ? SERIES_PORTS
    : isBinaryArithmetic(kind) ? ARITHMETIC_PORTS : CURVE_PORTS.get(kind) ?? DOMAIN_PORTS.get(kind);

const UNIT_COMPONENTS = [
  { axis: "x", name: "Unit X", nickname: "X", guid: "79f9fbb3-8f1d-4d9a-88a9-f7961b1012cd" },
  { axis: "y", name: "Unit Y", nickname: "Y", guid: "d3d195ea-2d59-4ffa-90b1-8b7ff3369f69" },
  { axis: "z", name: "Unit Z", nickname: "Z", guid: "9103c240-a6a9-4223-9b42-dbd19bf38e2b" },
] as const;

type PointExport = {
  unresolved: boolean;
  unit?: (typeof UNIT_COMPONENTS)[number];
  standalone?: Extract<PinValue, { kind: "Vec3" }>;
};
const coordinateScalar = (value: PinValue | undefined) =>
  (value?.kind === "Float" || value?.kind === "Int") && Number.isFinite(value.value);

function planPoint(node: NodeInstance, active: ReadonlySet<string>): PointExport {
  const unit = node.kind === "math.make_vec3" ? UNIT_COMPONENTS.find(component => component.name === node.label) : undefined;
  const factorAxes = unit ? [unit.axis] : POINT_AXES;
  const unresolved = POINT_AXES.some(axis => !active.has(axis) && node.params[axis] !== undefined &&
    !coordinateScalar(node.params[axis])) ||
    (node.params.gh_factor_persistent !== undefined &&
      !factorAxes.some(axis => active.has(axis) || coordinateScalar(node.params[axis])));
  // The label is a naming hint, not original-object provenance. Any other
  // authored axis must keep its own editable port, even when its value is zero.
  const singleAxis = unit && !POINT_AXES.some(axis => axis !== unit.axis &&
    (active.has(axis) || node.params[axis] !== undefined));
  if (node.kind === "input.vec3" && !unresolved && !POINT_AXES.some(axis => active.has(axis))) {
    const scalar = (axis: (typeof POINT_AXES)[number]) => {
      const value = node.params[axis];
      return value?.kind === "Float" || value?.kind === "Int" ? value.value : 0;
    };
    return { unresolved, standalone: { kind: "Vec3", value: { x: scalar("x"), y: scalar("y"), z: scalar("z") } } };
  }
  return { unresolved, unit: !unresolved && singleAxis ? unit : undefined };
}

export const TOMO3D_TO_GH_COMPONENT: Readonly<Record<string, { name: string; nickname: string; guid: string }>> =
  Object.freeze({
    "output.data_panel": {name:"Panel",nickname:"Panel",guid:GH_PANEL_GUID},
    "input.float_slider": GH_SLIDER,
    "input.int_slider": GH_SLIDER,
    "input.float_literal": GH_NUMBER,
    "input.float_list": GH_NUMBER,
    "input.float_tree": GH_NUMBER,
    "math.construct_domain": { name: "Construct Domain", nickname: "Dom", guid: "d1a28e95-cf96-4936-bf34-8bf142d731bf" },
    "math.deconstruct_domain": { name: "Deconstruct Domain", nickname: "DeDomain", guid: "825ea536-aebb-41e9-af32-8baeb2ecb590" },
    "list.series": GH_SERIES,
    "list.domain_range": { name: "Range", nickname: "Range", guid: "9445ca40-cc73-4861-a455-146308676855" },
    "list.length": { name: "List Length", nickname: "Lng", guid: "1817fd29-20ae-4503-b542-f0fb651e67d7" },
    "input.vec3": GH_POINT,
    "math.add": ghComponent("Addition", "A+B"),
    ...Object.fromEntries(BINARY_ARITHMETIC),
    "math.sin_cos": ghComponent("Sine", "Sin"),
    "math.remap": ghComponent("Remap Numbers", "Remap"),
    [STOCK_REMAP_EXPORT]: {name:"Remap Numbers",nickname:"ReMap",guid:GH_REMAP_GUID},
    "math.clamp": ghComponent("Clamp", "Clamp"),
    "math.make_vec3": CONSTRUCT_POINT,
    "math.break_vec3": ghComponent("Deconstruct", "Decon"),
    "curve.line": { name: "Line", nickname: "Ln", guid: "4c4e56eb-2f04-43f9-95a3-cc46a14f495a" },
    "curve.circle": { name: "Circle CNR", nickname: "Circle", guid: GH_CIRCLE_CNR_GUID },
    "curve.rectangle": ghComponent("Rectangle", "Rect"),
    "curve.polygon": ghComponent("Polygon", "Poly"),
    "curve.arc": ghComponent("Arc", "Arc"),
    [STOCK_ARC_EXPORT]: {name:"Arc",nickname:"Arc",guid:GH_ARC_GUID},
    [STOCK_CIRCLE_EXPORT]: {name:"Circle",nickname:"Circle",guid:GH_CIRCLE_PLANE_GUID},
    "curve.polyline": ghComponent("PolyLine", "PLine"),
    "solid.box": ghComponent("Box", "Box"),
    "solid.sphere": ghComponent("Sphere", "Sphere"),
    "solid.cylinder": ghComponent("Cylinder", "Cyl"),
    "solid.cone": ghComponent("Cone", "Cone"),
    "solid.torus": ghComponent("Torus", "Torus"),
    "solid.extrude": ghComponent("Extrude", "Extrude"),
    "solid.revolve": ghComponent("Revolve", "Revolve"),
    "solid.pipe": GH_PIPE,
    "nurbs.sweep1": ghComponent("Sweep1", "Sweep1"),
    "nurbs.sweep2": ghComponent("Sweep2", "Sweep2"),
    "list.loft_curve_list": ghComponent("Loft", "Loft"),
    "transform.move": ghComponent("Move", "Move"),
    "transform.rotate_z": ghComponent("Rotate", "Rotate"),
    "transform.scale": ghComponent("Scale", "Scale"),
    "transform.mirror": ghComponent("Mirror", "Mirror"),
    "solid.boolean_union": ghComponent("Solid Union", "SUnion"),
    "solid.boolean_difference": ghComponent("Solid Difference", "SDiff"),
    "curve.voronoi_2d": ghComponent("Voronoi", "Voronoi"),
    "output.viewport": ghComponent("Custom Preview", "Preview"),
  });

function componentFor(kind: string): { name: string; nickname: string; guid: string } {
  const mapped = TOMO3D_TO_GH_COMPONENT[kind];
  if (mapped) return mapped;
  // Unmapped V9 / plugin nodes degrade gracefully to a custom TOMO3D component.
  return { name: `TOMO3D ${kind}`, nickname: kind, guid: deterministicGuid(`gh-fallback:${kind}`) };
}

// ---------------------------------------------------------------------------
// Small helpers
// ---------------------------------------------------------------------------

function escapeXml(value: unknown): string {
  return String(value ?? "")
    .replace(/&/g, "&amp;")
    .replace(/</g, "&lt;")
    .replace(/>/g, "&gt;")
    .replace(/"/g, "&quot;")
    .replace(/'/g, "&apos;");
}

function pinNumber(value: PinValue | undefined, fallback: number, kind: "Float" | "Int"): number {
  if (value?.kind === "Float" || value?.kind === "Int") {
    const numeric = value.value;
    if (value.kind !== kind || !Number.isFinite(numeric)) return fallback;
    if (kind === "Int" && !Number.isInteger(numeric)) return fallback;
    return numeric;
  }
  // Preserve the old conversion for untagged legacy values and missing pins.
  const numeric = Number(value);
  return Number.isFinite(numeric) ? numeric : fallback;
}

function sanitizeFilename(name: string): string {
  const cleaned = name
    .trim()
    .replace(/[<>:"/\\|?*\u0000-\u001f]/g, "_")
    .replace(/\s+/g, "_")
    .replace(/_+/g, "_")
    .replace(/^_+|_+$/g, "");
  return cleaned || "tomo3d_blueprint";
}

function guidItem(name: string, guid: string, index?: number): string {
  return `<item name="${name}"${index === undefined ? "" : ` index="${index}"`} type_name="gh_guid" type_code="9">${guid}</item>`;
}

function stringItem(name: string, value: string): string {
  return `<item name="${name}" type_name="gh_string" type_code="10">${escapeXml(value)}</item>`;
}

// ---------------------------------------------------------------------------
// Node chunk builders
// ---------------------------------------------------------------------------

function sliderState(node: NodeInstance) {
  const kind = node.kind === "input.int_slider" ? "Int" : "Float";
  // The fresh Canvas slider has no stored limits and starts at 0..100.
  const value = pinNumber(node.params.value, 0, kind);
  const lower = pinNumber(node.params.min, 0, kind);
  const upper = pinNumber(node.params.max, lower + 100, kind);
  const usableUpper = upper > lower ? upper : lower + 100;
  // Editing limits in Canvas can leave the current value outside them.
  // Widen only the exported range rather than moving driven geometry.
  const min = Math.min(lower, value);
  const max = Math.max(usableUpper, value);
  let interval = kind === "Int" ? 1 : 0;
  let digits = 3;
  let changedArchivedAccuracy = false;
  const archive = node.params.gh_slider_original;
  if (archive?.kind === "String") {
    try {
      const raw: unknown = JSON.parse(archive.value);
      if (Array.isArray(raw) && raw.length === 5 && raw.every(x => typeof x === "string" && x !== "")) {
        const [savedInterval, savedDigits, savedMin, savedMax, savedValue] = raw.map(Number);
        // Replay only the original record at the same numeric state. On an
        // edit, do not export old constraints that may move the user's value.
        if (/^[0-3]$/.test(raw[0]) && /^-?\d+$/.test(raw[1]) && savedDigits === (savedDigits | 0)) {
          const matches = (key: string, expected: number) => {
            const param = node.params[key];
            return param?.kind === kind && Object.is(param.value, expected);
          };
          if ((savedInterval === 1) === (kind === "Int") &&
              Object.is(savedMin, min) && Object.is(savedMax, max) &&
              matches("min", savedMin) && matches("max", savedMax) && matches("value", savedValue)) {
            interval = savedInterval;
            digits = savedDigits;
          } else {
            changedArchivedAccuracy = savedInterval !== interval || savedDigits !== digits;
          }
        }
      }
    } catch { /* malformed provenance never replaces live slider values */ }
  }
  return { kind, value, min, max, interval, digits, changedArchivedAccuracy, expanded: value < lower || value > usableUpper };
}

function buildSliderChunk({ interval, digits, value, min, max }: ReturnType<typeof sliderState>): string {
  const item = (name: string, amount: number): string =>
    `<item name="${name}" type_name="gh_double" type_code="6">${numberText(amount)}</item>`;
  // Real GH_IO stores values as doubles and the slider accuracy in Interval
  // (GH_SliderAccuracy Float=0, Integer=1), independently of the value.
  return `<chunk name="Slider"><items count="7">${countItem("Digits", digits)}${countItem("GripDisplay", 1)}` +
    `${countItem("Interval", interval)}${item("Max", max)}${item("Min", min)}` +
    `${countItem("SnapCount", 0)}${item("Value", value)}</items></chunk>`;
}

// Reuse the path on an imported editable branch; its current values may have
// changed since the original GH_IO tree was saved as provenance.
interface GhTreeEntry {
  tag?: string;
  attrs?: Record<string, string>;
  children?: GhTreeEntry[];
  text?: string;
}

function numberBranchPath(original: PinValue | undefined): string {
  if (original?.kind === "String") {
    try {
      const entries = (parent: GhTreeEntry): GhTreeEntry[] =>
        (parent.children ?? []).flatMap(entry =>
          /^(chunks|items)$/i.test(entry.tag ?? "") ? entries(entry) : [entry]);
      const tree = JSON.parse(original.value) as GhTreeEntry;
      const branch = entries(tree).find(entry => (entry.attrs?.name ?? entry.tag)?.toLowerCase() === "branch");
      const path = branch && entries(branch).find(entry => entry.attrs?.name?.toLowerCase() === "path")?.text;
      if (path) return path;
    } catch {
      // A TOMO3D-authored branch needs no original GH metadata.
    }
  }
  return "{0}";
}

function buildNumberParameterChunk(node: NodeInstance, literals: string[]): string {
  const scalar = node.params.value, list = node.params.values;
  const values = node.kind === "input.float_literal" ? [scalar?.kind === "Float" ? scalar.value : 0]
    : list?.kind === "FloatList" ? list.value : [];
  const authoredTree = node.kind === "input.float_tree" && list?.kind === "FloatTree" ? list.value : undefined;
  // Stock GH_Path is nonempty and nonnegative. Use unoccupied singleton
  // paths for TOMO3D-only paths; the marker retains identity and order.
  const occupied = new Set(authoredTree?.filter(({path}) => path.length === 1).map(({path}) => path[0]));
  let free = 0;
  const authoredPaths = authoredTree?.map(({path}) => {
    if (path.length && path.every(index => index >= 0)) return [path];
    while (occupied.has(free)) free++;
    return [[free++], path];
  });
  if (authoredPaths) literals.push(stringItem("TOMO3D_NumberTree", `2:${JSON.stringify(authoredPaths)}`));
  const branches = authoredTree && authoredPaths
    ? authoredTree.map(({items}, index) => ({path: `{${authoredPaths[index][0].join(";")}}`, items}))
    : [{path:numberBranchPath(node.params.gh_number_persistent),items:values}];
  const count = (length: number) => `<item name="Count" type_name="gh_int32" type_code="3">${length}</item>`;
  const chunks = branches.map(({path,items},branch) => {
    const leaves=items.map((value,index)=>
      `<chunk name="Item" index="${index}"><items count="1"><item name="number" type_name="gh_double" type_code="6">${numberText(value)}</item></items></chunk>`);
    return `<chunk name="Branch" index="${branch}"><items count="2">${stringItem("Path",path)}${count(leaves.length)}</items>` +
      `<chunks count="${leaves.length}">${leaves.join("")}</chunks></chunk>`;
  });
  return `<chunk name="PersistentData"><items count="1">${count(chunks.length)}</items><chunks count="${chunks.length}">${chunks.join("")}</chunks></chunk>`;
}


const stockPortGuid = (node: string, kind: string, pin: string, direction: "input" | "output") => {
  const domain = kind === "math.make_vec3" || kind === "input.vec3" ? "stock-point"
    : CURVE_PORTS.has(kind) || kind === "solid.pipe" ? "stock-curve"
    : kind === "nurbs.loft" ? "stock-loft" : isBinaryArithmetic(kind) ? "stock-arithmetic" : "stock-domain";
  return deterministicGuid(`${domain}:${node}:${direction}:${pin}`);
};
const numberText = (n: number) => Object.is(n, -0) ? "-0" : String(n);
const countItem = (name: string, n: number) =>
  `<item name="${name}" type_name="gh_int32" type_code="3">${n}</item>`;
const boolItem = (name: string, value: boolean) =>
  `<item name="${name}" type_name="gh_bool" type_code="1">${value}</item>`;
const doubleItem = (name: string, value: number) =>
  `<item name="${name}" type_name="gh_double" type_code="6">${numberText(value)}</item>`;

function loftOptions(mode: LoftMode): string {
  const count = countItem("Count", 1);
  const items = boolItem("Adjust", false) + boolItem("Closed", false) + countItem("LoftEnds", 0) +
    countItem("LoftSimp", 0) + countItem("LoftType", mode) + countItem("Rebuild", 10) + doubleItem("Refit", 0.01);
  return `<chunk name="PersistentData"><items count="1">${count}</items><chunks count="1">` +
    `<chunk name="Branch" index="0"><items count="2">${stringItem("Path", "{0}")}${count}</items>` +
    `<chunks count="1"><chunk name="Item" index="0"><items count="7">${items}</items></chunk></chunks>` +
    `</chunk></chunks></chunk>`;
}

function stockPersistent(value: PinValue | undefined, pointItem: "vector" | "Coordinate", genericNumber = false): string {
  let item: string;
  let type = "";
  if (value?.kind === "Interval" && [value.value.start, value.value.end].every(Number.isFinite)) {
    const {start, end} = value.value;
    item = `<item name="Interval" type_name="gh_interval1d" type_code="60"><A>${numberText(start)}</A><B>${numberText(end)}</B></item>`;
  } else if (value?.kind === "Plane") {
    const frame=value.value;
    const coords=[frame.origin,frame.x_axis,frame.y_axis].flatMap(v=>[v.x,v.y,v.z]);
    if(!coords.every(Number.isFinite)) return "";
    const parts=["Ox","Oy","Oz","Xx","Xy","Xz","Yx","Yy","Yz"]
      .map((axis,i)=>`<${axis}>${numberText(coords[i])}</${axis}>`).join("");
    item=`<item name="plane" type_name="gh_plane" type_code="72">${parts}</item>`;
  } else if (value?.kind === "Vec3" && Object.values(value.value).every(Number.isFinite)) {
    const { x, y, z } = value.value;
    item = `<item name="${pointItem}" type_name="gh_point3d" type_code="51"><X>${numberText(x)}</X><Y>${numberText(y)}</Y><Z>${numberText(z)}</Z></item>`;
  } else if ((value?.kind === "Float" || value?.kind === "Int") && Number.isFinite(value.value)) {
    item = value.kind === "Int" ? countItem("number", value.value)
      : `<item name="number" type_name="gh_double" type_code="6">${numberText(value.value)}</item>`;
    // A generic arithmetic socket stores the exact GH Goo type with its datum.
    if (genericNumber) type = stringItem("TypeName", "Grasshopper.Kernel.Types.GH_Number");
  } else {
    return "";
  }
  const count = countItem("Count", 1);
  return `<chunk name="PersistentData"><items count="1">${count}</items><chunks count="1">` +
    `<chunk name="Branch" index="0"><items count="2">${stringItem("Path", "{0}")}${count}</items>` +
    `<chunks count="1"><chunk name="Item" index="0"><items count="${type ? 2 : 1}">${type}${item}</items></chunk></chunks>` +
    `</chunk></chunks></chunk>`;
}

// The importer archives this inactive value separately from the live Domain
// wire. Replay a single stock interval without changing the active graph.
function storedRangeDomain(value: PinValue | undefined): PinValue | undefined {
  if (value?.kind !== "String") return;
  interface ArchiveNode {
    tag?: string;
    attrs?: { name?: string; type?: string; type_code?: string };
    text?: string;
    children: ArchiveNode[];
  }
  const name = (item: ArchiveNode) => item.tag === "chunk" ? item.attrs?.name : item.tag;
  const entries = (item: ArchiveNode) => item.children.flatMap(child =>
    child.tag === "items" || child.tag === "chunks" ? child.children : [child]);
  try {
    const archive: ArchiveNode = JSON.parse(value.value);
    if (name(archive) !== "PersistentData") return;
    const branches = entries(archive).filter(child => name(child) === "Branch");
    if (branches.length !== 1) return;
    const leaves = entries(branches[0]).filter(child => name(child) === "Item" &&
      (child.tag === "chunk" || !child.attrs?.name));
    if (leaves.length !== 1) return;
    const fields = entries(leaves[0]);
    if (fields.length !== 1) return;
    const interval = fields[0];
    if (interval.attrs?.name !== "Interval" || (interval.attrs.type ?? interval.attrs.type_code) !== "60") return;
    const parts = interval.children.length
      ? ["A", "B"].map(axis => interval.children.find(child => child.tag === axis)?.text ?? "")
      : interval.text?.split(",");
    if (parts?.length !== 2 || parts.some(part => !part.trim())) return;
    const [start, end] = parts.map(Number);
    if (Number.isFinite(start) && Number.isFinite(end)) return { kind: "Interval", value: { start, end } };
  } catch {
    // Old or unrelated metadata is not a replacement for live geometry.
  }
}

function buildStockPort(
  node: NodeInstance, direction: "input" | "output", [pin, name, nickname, access]: StockPort,
  index: number, sources: readonly string[], fallback?: PinValue, loftMode?: LoftMode, stepsExpression?: string, trigDegrees?: boolean,
): string {
  const fixed = (node.kind === "curve.circle" && pin === "normal") || (node.kind === "solid.pipe" && pin === "caps");
  const range = node.kind === "list.domain_range";
  const storedDomain = range && pin === "domain" && direction === "input" && sources.length
    ? storedRangeDomain(node.params.gh_range_domain_persistent) : undefined;
  const value = fixed ? fallback : node.params[pin] ?? storedDomain ?? fallback;
  const arithmetic = isBinaryArithmetic(node.kind);
  const floatPort = trigDegrees !== undefined || (node.kind === "list.series" && pin !== "count") || arithmetic || node.kind === "math.make_vec3" || node.kind === "input.vec3" ||
    (pin === "radius" && (node.kind === "curve.circle" || node.kind === "solid.pipe"));
  const numeric = floatPort && value?.kind === "Int" ? { kind: "Float" as const, value: value.value }
    : range && pin === "steps" && value?.kind === "Float" &&
      !Object.is(value.value, -0) && Number.isInteger(value.value) && value.value >= -2147483648 && value.value <= 2147483647
      ? { kind: "Int" as const, value: value.value } : value;
  const options = loftMode !== undefined && pin === "options" ? loftOptions(loftMode) : "";
  const defaults = direction === "input"
    ? options || stockPersistent(numeric, pin === "normal" ? "vector" : "Coordinate", arithmetic) : "";
  // An explicit TOMO3D collector is flat; stock Loft must not split it into GH branches.
  const mapping = loftMode !== undefined && pin === "curves" ? countItem("DataMapping", 1) : "";
  const accessItem = access === undefined ? "" : countItem("Access", access);
  const units = direction === "input" && trigDegrees !== undefined ? boolItem("UseDegrees", trigDegrees) : "";
  const expression = range && pin === "steps" && direction === "input" && stepsExpression !== undefined
    ? stringItem("InternalExpression", stepsExpression) : "";
  return `<chunk name="param_${direction}" index="${index}"><items count="${4 + sources.length + (mapping ? 1 : 0) + (accessItem ? 1 : 0) + (expression ? 1 : 0) + (units ? 1 : 0)}">` +
    guidItem("InstanceGuid", stockPortGuid(node.id, node.kind, pin, direction)) +
    stringItem("Name", name) + stringItem("NickName", nickname) +
    countItem("SourceCount", sources.length) + sources.map((id, i) => guidItem("Source", id, i)).join("") + mapping + accessItem + expression + units +
    `</items>${defaults ? `<chunks count="1">${defaults}</chunks>` : ""}</chunk>`;
}

// Fold only the unedited adapter created by GH import. An edited or shared
// subtraction remains a normal stock Subtraction, so GH follows the edited
// graph instead of replaying a stale socket expression.
function foldRangeStepsAdapters(graph: BlueprintGraph): { graph: BlueprintGraph; expressions: Map<string, string> } {
  const expressions = new Map<string, string>();
  const adapters = graph.nodes.filter(node => node.kind === "math.sub" && node.params.gh_range_steps_socket?.kind === "String");
  if (!adapters.length) return { graph, expressions };
  const nodes = new Map(graph.nodes.map(node => [node.id, node]));
  const incoming = new Map<string, Wire[]>(), outgoing = new Map<string, Wire[]>();
  for (const wire of graph.wires) {
    const to = incoming.get(wire.to_node) ?? [];
    to.push(wire);
    incoming.set(wire.to_node, to);
    const from = outgoing.get(wire.from_node) ?? [];
    from.push(wire);
    outgoing.set(wire.from_node, from);
  }
  const folded = new Set<string>();
  const routes = new Map<Wire, Wire | null>();
  for (const helper of adapters) {
    const marker = helper.params.gh_range_steps_socket, b = helper.params.b;
    if (marker?.kind !== "String" ||
        b?.kind !== "Float" || b.value !== 1 || Object.keys(helper.params).length !== 2) continue;
    const ins = incoming.get(helper.id) ?? [], outs = outgoing.get(helper.id) ?? [];
    const [input] = ins, [output] = outs;
    if (ins.length !== 1 || outs.length !== 1 || input.to_pin !== "a" || output.from_pin !== "result") continue;
    const source = nodes.get(input.from_node), target = nodes.get(output.to_node);
    if (!source || !target || expressions.has(target.id)) continue;
    const targetWires = incoming.get(target.id) ?? [];
    const steps = target.kind === "list.domain_range" && output.to_pin === "steps" &&
      targetWires.filter(wire => wire.to_pin === "steps").length === 1;
    const count = target.kind === "list.range" && target.params.count_is_steps?.kind === "Bool" &&
      target.params.count_is_steps.value && output.to_pin === "count" && targetWires.length === 1;
    if (!steps && !count) continue;
    try {
      const provenance = JSON.parse(marker.value) as Partial<{
        expression: string; target: string; toPin: string; fromNode: string; fromPin: string; fromKind: string;
      }>;
      if (typeof provenance?.expression !== "string" || !/^[ \t]*x[ \t]*-[ \t]*1[ \t]*$/.test(provenance.expression) ||
          provenance.target !== target.id || provenance.toPin !== output.to_pin ||
          provenance.fromNode !== source.id || provenance.fromPin !== input.from_pin || provenance.fromKind !== source.kind) continue;
      expressions.set(target.id, provenance.expression);
      folded.add(helper.id);
      routes.set(input, { ...input, to_node: target.id, to_pin: output.to_pin });
      routes.set(output, null);
    } catch {
      // Malformed provenance does not change the user's live graph.
    }
  }
  return {
    expressions,
    graph: folded.size ? {
      ...graph,
      nodes: graph.nodes.filter(node => !folded.has(node.id)),
      wires: graph.wires.flatMap(wire => routes.has(wire) ? routes.get(wire) ?? [] : wire),
    } : graph,
  };
}

// Only collapse the exclusive unit multiplier inserted for this exact stock
// socket. An edited/shared multiplier remains an ordinary GH Multiplication
// and the trig socket accepts its already-degree value without reconversion.
function projectStockTrig(graph: BlueprintGraph): { graph: BlueprintGraph; plans: Map<string, TrigExport> } {
  const plans = new Map<string, TrigExport>();
  if (!graph.nodes.some(node => node.kind === "math.sin_cos" && node.params.gh_trig_output)) return { graph, plans };
  const drop = new Set<string>();
  const replacements = new Map<string, NodeInstance>(), routes = new Map<Wire, Wire | null>();
  const byId = new Map(graph.nodes.map(node => [node.id, node]));
  const into = new Map<string, Wire[]>(), out = new Map<string, Wire[]>();
  for (const wire of graph.wires) {
    const incoming = into.get(wire.to_node) ?? [];
    incoming.push(wire);
    into.set(wire.to_node, incoming);
    const outgoing = out.get(wire.from_node) ?? [];
    outgoing.push(wire);
    out.set(wire.from_node, outgoing);
  }
  for (const node of graph.nodes) {
    const pin = node.params.gh_trig_output, mode = node.params.gh_trig_degrees;
    if (node.kind !== "math.sin_cos" || pin?.kind !== "String" || (pin.value !== "sin" && pin.value !== "cos") ||
        mode?.kind !== "Bool" || out.get(node.id)?.some(w => w.from_pin !== pin.value)) continue;
    let degrees = true;
    const raw = node.params.gh_trig_original_angle, angle = node.params.angle_deg;
    const fallbackMatches = raw?.kind === "Float"
      ? angle?.kind === "Float" && Object.is(angle.value, raw.value * (180 / Math.PI))
      : angle === undefined;
    if (!mode.value && fallbackMatches) {
      const inputs = into.get(node.id) ?? [];
      if (!inputs.length) degrees = false;
      const [route] = inputs;
      const helper = route && byId.get(route.from_node);
      if (inputs.length === 1 && route.to_pin === "angle_deg" && route.from_pin === "result" &&
          helper?.kind === "math.mul" && Object.keys(helper.params).length === 2 &&
          helper.params.b?.kind === "Float" && helper.params.b.value === 180 / Math.PI &&
          helper.params.gh_trig_angle_target?.kind === "String" && helper.params.gh_trig_angle_target.value === node.id &&
          out.get(helper.id)?.length === 1) {
        const sources = into.get(helper.id) ?? [];
        if (sources.length === 1 && sources[0].to_pin === "a" && sources[0].from_node !== node.id) {
          routes.set(sources[0], { ...sources[0], to_node: node.id, to_pin: "angle_deg" });
          routes.set(route, null);
          drop.add(helper.id);
          degrees = false;
        }
      }
      if (!degrees && raw?.kind === "Float")
        replacements.set(node.id, { ...node, params: { ...node.params, angle_deg: raw } });
    }
    plans.set(node.id, { pin: pin.value, degrees });
  }
  return { plans, graph: {
    ...graph, nodes: graph.nodes.filter(node => !drop.has(node.id)).map(node => replacements.get(node.id) ?? node),
    wires: graph.wires.flatMap(wire => routes.has(wire) ? routes.get(wire) ?? [] : wire),
  } };
}

function lowerLiteralDomains(graph: BlueprintGraph): BlueprintGraph {
  const linked = new Set(graph.wires.filter(wire => wire.to_pin === "domain").map(wire => wire.to_node));
  const ids = new Set(graph.nodes.map(node => node.id));
  const wireIds = new Set(graph.wires.map(wire => wire.id));
  const helpers: NodeInstance[] = [];
  const links: BlueprintGraph["wires"] = [];
  for (const node of graph.nodes) {
    if (linked.has(node.id) || (node.kind !== "list.domain_range" && node.kind !== "math.deconstruct_domain")) continue;
    const literal = node.params.domain;
    // Keep the oriented operation for an unwired literal as well. In GHX
    // an explicit stock Domain source avoids interpreting it as legacy Count.
    const value = literal?.kind === "Interval" ? literal.value :
      literal === undefined && node.kind === "list.domain_range" ? { start: 0, end: 1 } : undefined;
    if (!value || ![value.start, value.end].every(Number.isFinite)) continue;
    const base = `ghx-domain:${node.id}`;
    let id = base, i = 2;
    while (ids.has(id) || wireIds.has(id)) id = `${base}:${i++}`;
    ids.add(id);
    wireIds.add(id);
    helpers.push({
      id, kind: "math.construct_domain", label: "Domain value",
      position: [node.position[0] - 240, node.position[1]],
      params: { start: { kind: "Float", value: value.start }, end: { kind: "Float", value: value.end } },
    });
    links.push({ id, from_node: id, from_pin: "domain", to_node: node.id, to_pin: "domain" });
  }
  return helpers.length ? { ...graph, nodes: [...graph.nodes, ...helpers], wires: [...graph.wires, ...links] } : graph;
}

// A stock Range with a literal Domain reopens as list.range. A positive
// literal Steps value carries a marker to distinguish it from legacy Count.
function lowerLiteralStepRanges(graph: BlueprintGraph, literalKinds: Map<string, "Int" | "Float">): BlueprintGraph {
  const liveSteps = new Map<string, boolean>();
  for (const wire of graph.wires) {
    liveSteps.set(wire.to_node, wire.to_pin === "count" && !liveSteps.has(wire.to_node));
  }
  const endpoint = (value: PinValue | undefined, fallback: number) =>
    value?.kind === "Int" && Number.isFinite(value.value) ? value.value : pinNumber(value, fallback, "Float");
  const lowered = new Set<string>();
  const nodes = graph.nodes.map(node => {
    const mode = node.params.count_is_steps;
    if (node.kind !== "list.range" || mode?.kind !== "Bool" || !mode.value || liveSteps.get(node.id) === false) return node;
    const steps = node.params.count ?? { kind: "Int" as const, value: 5 };
    if (!liveSteps.has(node.id)) {
      // A stock Steps datum is a positive signed Int32. Never round an
      // unsupported literal or mistake zero Steps for a one-sample Count.
      if ((steps.kind !== "Int" && steps.kind !== "Float") || !Number.isInteger(steps.value) ||
          steps.value <= 0 || steps.value > 2147483647) return node;
      literalKinds.set(node.id, steps.kind);
    }
    const start = endpoint(node.params.start, 0);
    const end = endpoint(node.params.end, 10);
    lowered.add(node.id);
    return { ...node, kind: "list.domain_range", params: {
      domain: { kind: "Interval" as const, value: { start, end } },
      steps,
    } };
  });
  return lowered.size ? {
    ...graph, nodes, wires: graph.wires.map(wire => lowered.has(wire.to_node) && wire.to_pin === "count"
      ? { ...wire, to_pin: "steps" } : wire),
  } : graph;
}

const SECTION_PINS = ["list_a", "list_b", ...Array.from({ length: 12 }, (_, i) => `c${i}`)];

function lowerStockLofts(graph: BlueprintGraph): { graph: BlueprintGraph; modes: Map<string, LoftMode> } {
  const modes = new Map<string, LoftMode>();
  const lofts = graph.nodes.filter(node => node.kind === "nurbs.loft");
  if (!lofts.length) return { graph, modes };
  const nodes = new Map(graph.nodes.map(node => [node.id, node]));
  const inputs = new Map<string, Wire[]>();
  for (const edge of graph.wires) {
    const incoming = inputs.get(edge.to_node) ?? [];
    incoming.push(edge);
    inputs.set(edge.to_node, incoming);
  }

  const projected: Wire[] = [];
  const collectors = new Set<string>();
  for (const loft of lofts) {
    const incoming = inputs.get(loft.id) ?? [];
    const root = incoming[0];
    if (incoming.length !== 1 || root.to_pin !== "curves" || root.from_pin !== "curves" ||
        (loft.params.polyline4_v1?.kind === "Bool" && loft.params.polyline4_v1.value)) continue;

    // Same section order as the native B-Rep resolver: list_a, list_b, c0..c11.
    const visited = new Set<string>();
    const sections: Wire[] = [];
    const leaves = new Set<string>();
    function collect(id: string): boolean {
      if (nodes.get(id)?.kind !== "list.collect_curves" || visited.has(id)) return false;
      visited.add(id);
      const inbound = inputs.get(id) ?? [];
      const slots = new Map(inbound.map(wire => [wire.to_pin, wire]));
      if (slots.size !== inbound.length || [...slots.keys()].some(pin => !SECTION_PINS.includes(pin))) return false;
      for (const [i, pin] of SECTION_PINS.entries()) {
        const wire = slots.get(pin);
        if (!wire) continue;
        if (i < 2) {
          if (wire.from_pin !== "curves" || !collect(wire.from_node)) return false;
        } else {
          // Do not lower to sampled or unresolved GH curves.
          if (wire.from_pin !== "curve" || nodes.get(wire.from_node)?.kind !== "curve.line" ||
              leaves.has(wire.from_node)) return false;
          leaves.add(wire.from_node);
          sections.push(wire);
        }
      }
      return true;
    }
    if (!collect(root.from_node) || sections.length < 2) continue;
    const chordLength = loft.params.chord_length?.kind === "Bool" && loft.params.chord_length.value;
    modes.set(loft.id, chordLength ? 0 : 5);
    for (const id of visited) collectors.add(id);
    sections.forEach((section, i) => projected.push({
      id: `ghx-loft:${loft.id}:${i}`, from_node: section.from_node, from_pin: section.from_pin,
      to_node: loft.id, to_pin: "curves",
    }));
  }
  if (!modes.size) return { graph, modes };

  // Other consumers still own their collector and any nested dependencies.
  // Prune only obsolete, export-private helpers; import recreates ordered collectors.
  const wires = graph.wires.filter(wire => !modes.has(wire.to_node));
  const retained = new Set(wires.filter(wire => collectors.has(wire.from_node) && !collectors.has(wire.to_node))
    .map(wire => wire.from_node));
  for (const id of retained) {
    for (const wire of inputs.get(id) ?? [])
      if (collectors.has(wire.from_node)) retained.add(wire.from_node);
  }
  const keep = (id: string) => !collectors.has(id) || retained.has(id);
  return {
    graph: { ...graph, nodes: graph.nodes.filter(node => keep(node.id)),
      wires: [...wires.filter(wire => keep(wire.from_node) && keep(wire.to_node)), ...projected] },
    modes,
  };
}

const pointValue = (x: number, y: number, z: number): PinValue => ({ kind: "Vec3", value: { x, y, z } });
const CURVE_DEFAULTS: Readonly<Record<string, Record<string, PinValue>>> = {
  "curve.line": { start: pointValue(0, 0, 0), end: pointValue(1, 0, 0) },
  "curve.circle": { center: pointValue(0, 0, 0), normal: pointValue(0, 0, 1), radius: { kind: "Float", value: 5 } },
  // A native Pipe has planar end caps, regardless of display resolution.
  "solid.pipe": { radius: { kind: "Float", value: 0.25 }, caps: { kind: "Int", value: 1 } },
};

// These named literals are understood by TOMO3D's GHX reader. Wires
// remain the input source for connected pins.
function buildGeometryLiteralItems(node: NodeInstance): string[] {
  const items: string[] = [];
  const append = (name: string, value: number) => {
    items.push(`<item name="${name}" type_name="gh_double" type_code="6">${numberText(value)}</item>`);
  };
  const number = (key: string) => {
    const pin = node.params[key];
    if ((pin?.kind === "Float" || pin?.kind === "Int") && Number.isFinite(pin.value)) append(key, pin.value);
  };
  const vector = (key: string, prefix: string) => {
    const pin = node.params[key] ?? CURVE_DEFAULTS[node.kind]?.[key];
    if (pin?.kind !== "Vec3") return;
    const { x, y, z } = pin.value;
    if ([x, y, z].every(Number.isFinite)) {
      append(prefix + "X", x);
      append(prefix + "Y", y);
      append(prefix + "Z", z);
    }
  };
  switch (node.kind) {
    case "curve.line":
      // Older readers recognize named XYZ fields, not nested point data on
      // component inputs. Keep those fields alongside the stock literals.
      vector("start", "Start");
      vector("end", "End");
      break;
    case "curve.circle":
      vector("center", "Center");
      number("segments"); // TOMO3D-only setting; not a stock CNR input.
      break;
    case "solid.pipe":
      number("segments"); // TOMO3D-only display-resolution setting.
      break;
    case "solid.box":
      for (const key of ["width", "depth", "height"]) number(key);
      vector("center", "Center");
      break;
    case "solid.sphere":
      number("radius");
      number("segments");
      vector("center", "Center");
      break;
    case "transform.move":
      vector("offset", "Offset");
      break;
  }
  return items;
}

const listItemPortGuid = (node: string, pin: string) => deterministicGuid(`list-item:${node}:out:${pin}`);
function buildNodeChunk(
  node: NodeInstance, index: number, wires: BlueprintGraph["wires"], sourceGuid: (wire: BlueprintGraph["wires"][number]) => string,
  point: PointExport | undefined, loftMode: LoftMode | undefined, literalStepsKind?: "Int" | "Float",
  stepsExpression?: string, trig?: TrigExport, authoredInstance?: string,
): string {
  const literals = buildGeometryLiteralItems(node);
  if (literalStepsKind) literals.push(stringItem("TOMO3D_RangeLiteralSteps", literalStepsKind));
  if (loftMode !== undefined) {
    // TOMO3D readback preserves the exact parameterization and display settings.
    literals.push(boolItem("chord_length", loftMode === 0));
    for (const key of ["u_steps", "v_steps", "u_samples", "v_samples"]) {
      const value = node.params[key];
      if (value?.kind === "Int") literals.push(doubleItem(key, value.value));
    }
  }
  const instanceGuid = authoredInstance ?? deterministicGuid(`node:${node.id}`);
  const [x, y] = node.position;
  const outgoing = wires.filter((wire) => wire.from_node === node.id);
  const incoming = wires.filter((wire) => wire.to_node === node.id);
  const listItem = readListItemParameterData(node.params.gh_list_item_parameter_data);
  const unit = point?.unit;
  const slider = isSliderParameter(node.kind) ? sliderState(node) : undefined;
  const component = trig ? STOCK_TRIG[trig.pin] : listItem ? { name: "List Item", nickname: "Item", guid: GH_LIST_ITEM_GUID } : loftMode !== undefined ? GH_LOFT : unit ?? (point && !point.unresolved && !point.standalone
    ? CONSTRUCT_POINT : componentFor(point?.unresolved ? "gh.unmapped" : node.kind));
  const stock: StockPorts | undefined = trig ? trigPorts(trig) : loftMode !== undefined ? LOFT_PORTS : unit
    ? { inputs: [[unit.axis, "Factor", "F"]], outputs: [["vec", "Unit vector", "V"]] }
    : point ? point.unresolved || point.standalone ? undefined : POINT_PORTS : stockPortsFor(node.kind);

  const chunks: string[] = [
    `<chunk name="Attributes"><items count="1"><item name="Pivot" type_name="gh_drawing_pointf" type_code="31"><X>${x}</X><Y>${y}</Y></item></items></chunk>`,
  ];
  // Stock standalone parameters use the Container InstanceGuid for fan-out.
  if (listItem) {
    const original = node.params.gh_list_item_original;
    if (original?.kind === "String") literals.push(stringItem(GH_LIST_ITEM_ORIGINAL, original.value));
    chunks.push(listItemPortXml(listItem, (port, direction, i) => {
      const slot = listItemPin(port, i, direction);
      const pin = node.kind !== "list.get_float" ? slot : slot === "list" ? "values" : slot === "item" ? "value" : slot;
      if (direction === "out") return { guid: listItemPortGuid(node.id, pin) };
      const index = node.params.index;
      const indexValue = node.kind === "list.get_float" && slot === "index" && index?.kind === "Int" &&
        Number.isInteger(index.value) && index.value >= -2147483648 && index.value <= 2147483647 ? index.value : undefined;
      return { guid: deterministicGuid(`list-item:${node.id}:in:${pin}`), indexValue,
        sources: incoming.filter(w => w.to_pin === pin).map(sourceGuid) };
    }));
  } else if (slider) {
    // Older TOMO3D readers infer mode from SliderType, not stock Interval.
    literals.push(countItem("SourceCount", 0), stringItem("SliderType", slider.kind === "Int" ? "Integer" : "Float"));
    chunks.push(buildSliderChunk(slider));
  } else if (isNumberParameter(node.kind)) chunks.push(buildNumberParameterChunk(node, literals));
  else if (point?.standalone) {
    literals.push(countItem("SourceCount", 0));
    chunks.push(stockPersistent(point.standalone, "Coordinate"));
  }
  else if (stock) {
    // Make Vec3 defaults to zero on an absent axis, whereas stock Unit
    // defaults to one. Author the zero when exporting an absent Factor.
    const fallback: PinValue | undefined = unit && !node.params.gh_factor_persistent
      ? { kind: "Float", value: 0 } : undefined;
    stock.inputs.forEach((port, i) => {
      const sources = incoming.filter(wire => wire.to_pin === port[0]).map(sourceGuid);
      const arithmeticDefault: PinValue | undefined = isBinaryArithmetic(node.kind)
        ? { kind: "Float", value: node.kind === "math.pow" ? 2
          : node.kind === "math.mul" || (node.kind === "math.div" && port[0] === "b") ? 1 : 0 }
        : undefined;
      chunks.push(buildStockPort(node, "input", port, i, sources,
        CURVE_DEFAULTS[node.kind]?.[port[0]] ?? arithmeticDefault ??
        (stock === SERIES_PORTS ? SERIES_DEFAULTS[port[0]] : fallback), loftMode, stepsExpression, trig?.degrees));
    });
    // These stock components have no counterpart to the TOMO3D resolution input.
    if (node.kind === "curve.circle" || node.kind === "solid.pipe") {
      const segments = incoming.filter(wire => wire.to_pin === "segments").map(sourceGuid);
      if (segments.length) chunks.push(buildStockPort(node, "input", ["segments", "Segments", "Segments"], stock.inputs.length, segments));
    }
    stock.outputs.forEach((port, i) => chunks.push(buildStockPort(node, "output", port, i, [])));
  }
  else {
    const emitted=new Set<string>();
    for (const wire of outgoing) {
      const address=sourceGuid(wire);
      if(emitted.has(address))continue;
      chunks.push(
        `<chunk name="param_output" index="${emitted.size}"><items count="2">${guidItem("InstanceGuid", address)}${stringItem("Name", wire.from_pin)}</items></chunk>`,
      );
      emitted.add(address);
    }
  }
  if (!stock && !slider && !listItem) incoming.forEach((wire, wireIndex) => {
    chunks.push(
      `<chunk name="param_input" index="${wireIndex}"><items count="3">${guidItem("InstanceGuid", paramGuid(wire.id, "in"))}${stringItem("Name", wire.to_pin)}${guidItem("Source", sourceGuid(wire))}</items></chunk>`,
    );
  });

  const nickname = slider || (stock && !unit && stock !== PIPE_PORTS && stock !== POWER_PORTS && stock !== LOFT_PORTS && !CURVE_PORTS.has(node.kind))
    ? node.label || component.nickname : component.nickname;
  return (
    `<chunk name="Object" index="${index}">` +
    `<items count="2">${guidItem("GUID", component.guid)}${stringItem("Name", component.name)}</items>` +
    `<chunks count="1"><chunk name="Container">` +
    `<items count="${3 + literals.length}">${guidItem("InstanceGuid", instanceGuid)}${stringItem("Name", component.name)}${stringItem("NickName", nickname)}${literals.join("")}</items>` +
    `<chunks count="${chunks.length}">${chunks.join("")}</chunks>` +
    `</chunk></chunks>` +
    `</chunk>`
  );
}

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

export function exportBlueprintToGhx(
  graph: BlueprintGraph,
  options: { title?: string } = {},
): GhxExportResult {
  // Keep the legacy GUID seed for unnamed graphs across the display-name change.
  const documentName = options.title || graph.name;
  const title = documentName || "tomo3d_blueprint";
  const literalStepsKinds = new Map<string, "Int" | "Float">();
  const trig = projectStockTrig(foldStockRotate3D(graph));
  const ranges = foldRangeStepsAdapters(projectStockCircles(foldStockArcs(foldStockScalarRemaps(trig.graph))));
  const lofts = lowerStockLofts(lowerLiteralStepRanges(lowerLiteralDomains(ranges.graph), literalStepsKinds));
  graph = lofts.graph;
  const kinds = new Map(graph.nodes.map(node => [node.id, node.kind]));
  const pointInputs = new Map<string, Set<string>>();
  for (const wire of graph.wires) {
    const kind = kinds.get(wire.to_node);
    if (kind !== "math.make_vec3" && kind !== "input.vec3") continue;
    const inputs = pointInputs.get(wire.to_node) ?? new Set<string>();
    inputs.add(wire.to_pin);
    pointInputs.set(wire.to_node, inputs);
  }
  const points = new Map(graph.nodes.filter(node => node.kind === "math.make_vec3" || node.kind === "input.vec3")
    .map(node => [node.id, planPoint(node, pointInputs.get(node.id) ?? new Set<string>())]));
  const nodeById = new Map(graph.nodes.map(node => [node.id, node]));
  const streamArchives = new Map(graph.nodes.map(node => [node.id, readStockStreamArchive(node.params.gh_stock_stream_archive)]));
  const streamPortGuid = (id: string, original: string) => deterministicGuid(`stock-stream:${id}:${original}`);
  const treeArchives = new Map(graph.nodes.map(node => [node.id, readStockTreeArchive(node.params.gh_stock_tree_archive)]));
  const treePortGuid = (node: string, port: string) => deterministicGuid(`stock-tree:${node}:${port}`);
  const panelArchives = new Map(graph.nodes.filter(node=>(node.kind==="gh.unmapped"||node.kind==="output.data_panel"))
    .map(node=>[node.id,readStockPanelArchive(node.params.gh_stock_panel_archive)??(node.kind==="output.data_panel"?freshStockPanelArchive(deterministicGuid(`node:${node.id}`),node.label??"Panel"):undefined)]));
  const arcArchives = new Map(graph.nodes.filter(node=>node.kind==="gh.unmapped")
    .map(node=>[node.id,readStockArcArchive(node.params.gh_stock_arc_original)]));
  const arcPortGuid = (node: string, pin: string, dir: "in" | "out") => deterministicGuid(`stock-arc:${node}:${dir}:${pin}`);
  const mapperArchives = new Map(graph.nodes.filter(node => node.kind === "gh.unmapped")
    .map(node => [node.id, readStockGraphMapperArchive(node.params.gh_stock_graph_mapper_archive)]));
  const stockBooleans = new Map(graph.nodes.flatMap(node => {
    const archive = readStockBooleanArchive(node.params.gh_stock_boolean_original);
    return archive && (node.kind === STOCK_BOOLEAN_RELAY || node.kind === "gh.unmapped") ? [[node.id,archive] as const] : [];
  }));
  const stockBooleanToggles = new Map(graph.nodes.flatMap(node => {
    const archive = node.kind === "input.bool_toggle" && readBooleanToggleArchive(node.params.gh_stock_boolean_toggle_original);
    return archive ? [[node.id,archive] as const] : [];
  }));
  const booleanInputs = new Map<string, Wire[]>();
  for (const wire of graph.wires) if (stockBooleans.has(wire.to_node) && wire.to_pin === "value") {
    const rows = booleanInputs.get(wire.to_node) ?? [];
    rows.push(wire); booleanInputs.set(wire.to_node,rows);
  }
  const booleanGuid = (id:string) => /^[0-9a-f]{8}(?:-[0-9a-f]{4}){3}-[0-9a-f]{12}$/i.test(id)
    ? id : deterministicGuid(`node:${id}`);
  const stockPointInputs = new Map<string, Wire[]>();
  for (const wire of graph.wires) if (nodeById.get(wire.to_node)?.params.gh_stock_point_original) {
    const rows = stockPointInputs.get(wire.to_node) ?? []; rows.push(wire); stockPointInputs.set(wire.to_node, rows);
  }
  const stockPoints = new Map(graph.nodes.flatMap(node => {
    const archive = readStockPointArchive(node.params.gh_stock_point_original);
    if (!archive) return [];
    const inputs = stockPointInputs.get(node.id) ?? [];
    const edited = node.kind === "input.vec3" && !inputs.length ? stockPointCoordinate(node.params) : undefined;
    return edited || node.kind === "gh.unmapped" ? [[node.id, {archive, inputs, edited}] as const] : [];
  }));
  const deconstructInputs = new Map<string, Wire[]>(), deconstructOutputs = new Map<string, Wire[]>();
  for (const w of graph.wires) {
    if (nodeById.get(w.from_node)?.params.gh_stock_deconstruct_point_original) {
      const list = deconstructOutputs.get(w.from_node) ?? []; list.push(w); deconstructOutputs.set(w.from_node,list);
    }
    if (nodeById.get(w.to_node)?.params.gh_stock_deconstruct_point_original) {
      const list = deconstructInputs.get(w.to_node) ?? []; list.push(w); deconstructInputs.set(w.to_node,list);
    }
  }
  const deconstructs = new Map(graph.nodes.flatMap(n => {
    const archive = readStockDeconstructPoint(n.params.gh_stock_deconstruct_point_original);
    if (!archive) return [];
    const inputs = deconstructInputs.get(n.id) ?? [], outputs = deconstructOutputs.get(n.id) ?? [];
    if (n.kind === "gh.unmapped") return [[n.id,{archive,inputs,edited:undefined}] as const];
    const value = n.params.vec;
    const edited = value?.kind === "Vec3" && [value.value.x,value.value.y,value.value.z].every(Number.isFinite) ? value.value : undefined;
    if (n.kind !== "math.break_vec3" || inputs.some(w=>w.to_pin!=="vec") || outputs.some(w=>!["x","y","z"].includes(w.from_pin)) ||
        (value !== undefined && !edited)) return [];
    return [[n.id,{archive,inputs,edited}] as const];
  }));
  const deconstructGuid = (id:string, pin:string, direction:"in"|"out") =>
    deterministicGuid(`stock-deconstruct-point:${id}:${direction}:${pin}`);
  const stockLists = new Map(graph.nodes.flatMap(node => {
    const archive = readStockListArchive(node.params.gh_stock_list_original);
    return archive && (node.kind === "gh.unmapped" || node.kind === "list.curve_divide" && archive.flavor === "divide")
      ? [[node.id, archive] as const] : [];
  }));
  const listInputs = new Map<string, Map<string, Wire[]>>();
  const listSourceSockets = new Set<string>();
  for (const w of graph.wires) if (stockLists.has(w.to_node)) {
    const ports = listInputs.get(w.to_node) ?? new Map<string, Wire[]>();
    const rows = ports.get(w.to_pin) ?? [];
    rows.push(w);
    ports.set(w.to_pin, rows);
    listInputs.set(w.to_node, ports);
    // Keep a single fallback output when this producer fans out to an authored list port.
    listSourceSockets.add(`${w.from_node}\0${w.from_pin}`);
  }
  const divideDomains2 = new Map(graph.nodes.flatMap(node => {
    const archive = node.kind === "gh.unmapped" && readStockDivideDomain2(node.params.gh_stock_divide_domain2_original);
    return archive ? [[node.id, archive] as const] : [];
  }));
  const divideDomain2Inputs = new Map<string, Wire[]>();
  const divideDomain2SourceGuids = new Map<string, string>();
  const divideDomain2SliderIds = new Map<string, string>();
  for (const wire of graph.wires) if (divideDomains2.has(wire.to_node)) {
    const rows = divideDomain2Inputs.get(wire.to_node) ?? [];
    rows.push(wire);
    divideDomain2Inputs.set(wire.to_node, rows);
    // This receipt belongs to the live producer/slot, not the old target
    // index alone. Use it only while that endpoint is still connected.
    const address = stockDivideDomain2Source(nodeById.get(wire.to_node)?.params.gh_stock_divide_domain2_sources, wire);
    if (!address) continue;
    const kind = kinds.get(wire.from_node);
    if (kind && isSliderParameter(kind) && address === wire.from_node.toLowerCase())
      divideDomain2SliderIds.set(wire.from_node, address);
    else if (kind === "gh.unmapped") divideDomain2SourceGuids.set(`${wire.from_node}\0${wire.from_pin}`, address);
  }
  const circleCnrs = new Map(graph.nodes.flatMap(node => {
    const archive = node.kind === "gh.unmapped" && readStockCircleCnr(node.params.gh_stock_circle_cnr_original);
    return archive ? [[node.id, archive] as const] : [];
  }));
  const cnrInputs = new Map<string, Map<string, Wire[]>>();
  const cnrSourceSockets = new Set<string>();
  for (const wire of graph.wires) if (circleCnrs.has(wire.to_node)) {
    const pins = cnrInputs.get(wire.to_node) ?? new Map<string, Wire[]>();
    const rows = pins.get(wire.to_pin) ?? [];
    rows.push(wire);
    pins.set(wire.to_pin, rows);
    cnrInputs.set(wire.to_node, pins);
    cnrSourceSockets.add(`${wire.from_node}\0${wire.from_pin}`);
  }
  const dispatches=new Map(graph.nodes.filter(n=>(n.kind==="gh.unmapped"||n.kind==="list.dispatch")&&n.params.gh_stock_dispatch_original)
    .map(n=>[n.id,readStockDispatchArchive(n.params.gh_stock_dispatch_original)]));
  const dispatchGuid=(id:string,pin:string,dir:"in"|"out")=>deterministicGuid(`stock-dispatch:${id}:${dir}:${pin}`);
  const constructPlanes = new Map(graph.nodes.filter(n => n.kind === "gh.unmapped" && n.params.gh_stock_construct_plane_original)
    .map(n => [n.id,readStockConstructPlaneArchive(n.params.gh_stock_construct_plane_original)]));
  const constructPlaneGuid = (id:string,pin:string,dir:"in"|"out") => deterministicGuid(`stock-construct-plane:${id}:${dir}:${pin}`);
  const areas = new Map(graph.nodes.filter(n => n.kind === "gh.unmapped" && n.params.gh_stock_area_original)
    .map(n => [n.id, readStockAreaArchive(n.params.gh_stock_area_original)]));
  const areaGuid = (id:string, pin:string, dir:"in"|"out") => deterministicGuid(`stock-area:${id}:${dir}:${pin}`);
  const expressionInputs=new Map<string,Wire[]>();
  for(const w of graph.wires)if(nodeById.get(w.to_node)?.params.gh_expression_original){
    const rows=expressionInputs.get(w.to_node)??[];rows.push(w);expressionInputs.set(w.to_node,rows);
  }
  const expressions=new Map(graph.nodes.filter(n=>n.kind==="gh.unmapped"||n.kind==="math.expression_scalar")
    .map(n=>[n.id,readStockExpressionArchive(n.params.gh_expression_original)]));
  const expressionGuid=(id:string,pin:string,dir:"in"|"out")=>deterministicGuid(`stock-expression:${id}:${dir}:${pin}`);
  const rotateInputs=new Map<string,Wire[]>();
  for(const w of graph.wires) if(nodeById.get(w.to_node)?.params.gh_stock_rotate3d_original){
    const list=rotateInputs.get(w.to_node)??[];list.push(w);rotateInputs.set(w.to_node,list);
  }
  const rotations=new Map(graph.nodes.filter(n=>n.kind==="gh.unmapped"||n.kind===STOCK_ROTATE3D_EXPORT)
    .map(n=>[n.id,readStockRotate3DArchive(n.params.gh_stock_rotate3d_original)]));
  // Two Rotate 3D consumers can share one output of a still-opaque
  // producer (Tower's Remap and Box Properties). The generic writer
  // must not turn their one socket into independently named outputs.
  const rotateOpaqueSockets=new Set(graph.wires.filter(w=>rotations.get(w.to_node)&&kinds.get(w.from_node)==="gh.unmapped")
    .map(w=>`${w.from_node}\0${w.from_pin}`));
  // A divide point or tangent feeding the stock frame may fan out elsewhere.
  // The generic emitter must declare one socket, not a new output per consumer.
  const planeSourceSockets = new Set(graph.wires.filter(w => constructPlanes.get(w.to_node))
    .map(w => `${w.from_node}\0${w.from_pin}`));
  const dispatchSources=new Set(graph.wires.filter(w=>dispatches.get(w.to_node)).map(w=>`${w.from_node}\0${w.from_pin}`));
  const areaOpaqueSockets = new Set(graph.wires.filter(w => areas.get(w.to_node) && kinds.get(w.from_node) === "gh.unmapped")
    .map(w => `${w.from_node}\0${w.from_pin}`));
  const rotateGuid=(id:string,pin:string,dir:"in"|"out")=>deterministicGuid(`stock-rotate3d:${id}:${dir}:${pin}`);
  const negativeInputs = new Map<string, Wire[]>(), negativeOutputs = new Map<string, Wire[]>();
  for (const wire of graph.wires) {
    const source = nodeById.get(wire.from_node), target = nodeById.get(wire.to_node);
    if (source?.params.gh_stock_negative_original) {
      const rows = negativeOutputs.get(source.id) ?? []; rows.push(wire); negativeOutputs.set(source.id, rows);
    }
    if (target?.params.gh_stock_negative_original) {
      const rows = negativeInputs.get(target.id) ?? []; rows.push(wire); negativeInputs.set(target.id, rows);
    }
  }
  const negatives = new Map(graph.nodes.filter(n => n.params.gh_stock_negative_original).map(n =>
    [n.id, stockNegativeExport(n, negativeInputs.get(n.id) ?? [], negativeOutputs.get(n.id) ?? [])]));
  const negativeGuid = (id: string, pin: string, output: boolean) => deterministicGuid(`stock-negative:${id}:${output}:${pin}`);
  const sourceGuid = (wire: BlueprintGraph["wires"][number]) => {
    const kind = kinds.get(wire.from_node) ?? "";
    const source = nodeById.get(wire.from_node);
    const port = streamArchives.get(wire.from_node)?.outputs[wire.from_pin];
    const list = stockLists.get(wire.from_node);
    if (list) return stockListPortGuid(list, wire.from_node, "out", wire.from_pin, deterministicGuid);
    const domain2 = divideDomains2.get(wire.from_node);
    if (domain2) return stockDivideDomain2PortGuid(domain2, wire.from_node, "out", wire.from_pin, deterministicGuid);
    const cnr = circleCnrs.get(wire.from_node);
    if (cnr) return stockCircleCnrPortGuid(cnr, wire.from_node, "out", wire.from_pin, deterministicGuid);
    if(dispatches.get(wire.from_node))return dispatchGuid(wire.from_node,wire.from_pin,"out");
    if (constructPlanes.get(wire.from_node)) return constructPlaneGuid(wire.from_node,wire.from_pin,"out");
    if (areas.get(wire.from_node)) return areaGuid(wire.from_node,wire.from_pin,"out");
    if (expressions.get(wire.from_node)) return expressionGuid(wire.from_node,wire.from_pin,"out");
    if (rotations.get(wire.from_node)) return rotateGuid(wire.from_node,wire.from_pin,"out");
    if (deconstructs.has(wire.from_node)) return deconstructGuid(wire.from_node,wire.from_pin,"out");
    if (wire.from_pin === "value" && (stockBooleans.has(wire.from_node) || stockBooleanToggles.has(wire.from_node)))
      return booleanGuid(wire.from_node);
    if (stockPoints.has(wire.from_node) && wire.from_pin === "vec") return deterministicGuid(`node:${wire.from_node}`);
    if (negatives.get(wire.from_node)) return negativeGuid(wire.from_node, wire.from_pin, true);
    if (port) return streamPortGuid(wire.from_node, port);
    const tree = treeArchives.get(wire.from_node);
    if (tree?.standalone) return deterministicGuid(`node:${wire.from_node}`);
    if (tree?.outputGuid) return treePortGuid(wire.from_node, tree.outputGuid);
    if (arcArchives.get(wire.from_node) && ["curve", "gh_arc_length"].includes(wire.from_pin))
      return arcPortGuid(wire.from_node, wire.from_pin, "out");
    if (mapperArchives.get(wire.from_node) && wire.from_pin === "graph_mapper")
      return deterministicGuid(`node:${wire.from_node}`);
    if(panelArchives.get(wire.from_node)) return deterministicGuid(`node:${wire.from_node}`);
    if (source && readListItemParameterData(source.params.gh_list_item_parameter_data))
      return listItemPortGuid(wire.from_node, wire.from_pin);
    const point = points.get(wire.from_node);
    if (isNumberParameter(kind) || isSliderParameter(kind) || point?.standalone)
      return divideDomain2SliderIds.get(wire.from_node) ?? deterministicGuid(`node:${wire.from_node}`);
    const trigSource = trig.plans.get(wire.from_node);
    const ports = trigSource ? trigPorts(trigSource) : lofts.modes.has(wire.from_node) ? LOFT_PORTS
      : point ? point.unresolved ? undefined : POINT_PORTS : stockPortsFor(kind);
    if (ports?.outputs.some(port => port[0] === wire.from_pin))
      return stockPortGuid(wire.from_node, kind, wire.from_pin, "output");
    const opaqueSocket=`${wire.from_node}\0${wire.from_pin}`;
    const domain2Source = divideDomain2SourceGuids.get(opaqueSocket);
    if (domain2Source) return domain2Source;
    if (rotateOpaqueSockets.has(opaqueSocket))
      return deterministicGuid(`rotate3d-shared-existing-source:${opaqueSocket}`);
    if (areaOpaqueSockets.has(opaqueSocket))
      return deterministicGuid(`area-shared-existing-source:${opaqueSocket}`);
    if (planeSourceSockets.has(opaqueSocket))
      return deterministicGuid(`construct-plane-shared-existing-source:${opaqueSocket}`);
    if(dispatchSources.has(opaqueSocket))return deterministicGuid(`dispatch-shared-existing-source:${opaqueSocket}`);
    if (listSourceSockets.has(opaqueSocket)) return deterministicGuid(`stock-list-shared-existing-source:${opaqueSocket}`);
    if (cnrSourceSockets.has(opaqueSocket)) return deterministicGuid(`stock-circle-cnr-shared-source:${opaqueSocket}`);
    return paramGuid(wire.id,"out");
  };
  const nodeChunks = graph.nodes.map((node, index) => {
    const list = stockLists.get(node.id);
    if (list) {
      const instance = stockListInstanceGuid(list, node.id, deterministicGuid);
      return stockListArchiveXml(list, index, instance, node.position,
        (direction, pin) => stockListPortGuid(list, node.id, direction, pin, deterministicGuid),
        pin => {
          const inputs = listInputs.get(node.id)?.get(pin) ?? [];
          const sources = inputs.map(sourceGuid);
          return list.flavor === "vector" ? stockVectorSources(sources, inputs, node.params.gh_stock_vector_unresolved) : sources;
        }, list.flavor === "divide" && node.kind === "list.curve_divide" ? node.params : undefined);
    }
    const domain2 = divideDomains2.get(node.id);
    if (domain2) return stockDivideDomain2Xml(domain2, index, stockDivideDomain2Instance(domain2, node.id, deterministicGuid), node.position,
      (dir, pin) => stockDivideDomain2PortGuid(domain2, node.id, dir, pin, deterministicGuid),
      pin => (divideDomain2Inputs.get(node.id) ?? []).filter(w => w.to_pin === pin).map(sourceGuid));
    const cnr = circleCnrs.get(node.id);
    if (cnr) {
      const instance = cnr.instance === node.id.toLowerCase() ? cnr.instance : deterministicGuid(`node:${node.id}`);
      return stockCircleCnrXml(cnr, index, instance, node.position,
        (dir, pin) => stockCircleCnrPortGuid(cnr, node.id, dir, pin, deterministicGuid),
        pin => (cnrInputs.get(node.id)?.get(pin) ?? []).map(sourceGuid));
    }
    const dispatch=dispatches.get(node.id);
    if(dispatch){
      const inputs=graph.wires.filter(w=>w.to_node===node.id);
      const wiresFor=(pin:string)=>inputs.filter(w=>w.to_pin===pin||pin==="list"&&node.kind==="list.dispatch"&&w.to_pin==="points");
      const missing=new Set<string>(),receipt=node.params.gh_stock_dispatch_missing;
      if(receipt?.kind==="String")try{
        const saved:unknown=JSON.parse(receipt.value);
        if(saved&&typeof saved==="object")for(const [pin,state] of Object.entries(saved))
          if(dispatch.inputs.has(pin)&&state===stockDispatchWireState(wiresFor(pin)))missing.add(pin);
      }catch{/* Invalid provenance cannot create a wire. */}
      const pattern=node.kind==="list.dispatch"&&!wiresFor("pattern").length?stockDispatchEditedMask(node.params.pattern):undefined;
      const authored=stockDispatchMask(dispatch);
      const edit=pattern&&authored.kind==="flat"&&JSON.stringify(pattern)!==JSON.stringify(authored.effective)?pattern:undefined;
      const storedList=dispatch.inputs.get("list"),points=node.params.points;
      const originalPoints=storedList&&stockDispatchStoredPoints(storedList);
      const pointEdit=node.kind==="list.dispatch"&&originalPoints&&points?.kind==="Vec3List"&&!wiresFor("list").length&&
        points.value.every(p=>[p.x,p.y,p.z].every(Number.isFinite))&&JSON.stringify(points.value)!==JSON.stringify(originalPoints)
        ? points.value:undefined;
      return stockDispatchArchiveXml(dispatch,index,deterministicGuid(`node:${node.id}`),node.position,
        (pin,dir)=>dispatchGuid(node.id,pin,dir),pin=>wiresFor(pin).map(sourceGuid),missing,undefined,edit,pointEdit);
    }
    const constructPlane = constructPlanes.get(node.id);
    if (constructPlane) {
      const inputs = graph.wires.filter(w => w.to_node === node.id);
      const missing = new Set<string>(), receipt = node.params.gh_stock_construct_plane_missing;
      if (receipt?.kind === "String") try {
        const saved: unknown = JSON.parse(receipt.value);
        if (saved && typeof saved === "object") for (const [pin,state] of Object.entries(saved)) {
          if (constructPlane.inputs.has(pin) && state === constructPlaneWireState(inputs.filter(w => w.to_pin === pin)))
            missing.add(pin);
        }
      } catch { /* Invalid provenance cannot create a wire. */ }
      return stockConstructPlaneXml(constructPlane,index,deterministicGuid(`node:${node.id}`),node.position,
        (pin,dir) => constructPlaneGuid(node.id,pin,dir),pin => inputs.filter(w => w.to_pin === pin).map(sourceGuid),missing);
    }
    const area = areas.get(node.id);
    if (area) {
      const inputs = graph.wires.filter(w => w.to_node === node.id);
      const missing = node.params.gh_stock_area_missing;
      return stockAreaArchiveXml(area,index,deterministicGuid(`node:${node.id}`),node.position,
        (pin,dir) => areaGuid(node.id,pin,dir), pin => inputs.filter(w => w.to_pin === pin).map(sourceGuid),
        missing?.kind === "String" && missing.value === stockAreaWireState(inputs.filter(w => w.to_pin === "geometry")));
    }
    const expression=expressions.get(node.id);
    if(expression){
      const inputs=expressionInputs.get(node.id)??[];
      const wirePin=(wire:Wire)=>{
        if(wire.to_pin==="expression"&&expression.flavor==="evaluate")return "formula";
        if(expression.inputs.has(wire.to_pin))return wire.to_pin;
        // Older imported opaque graphs used the authored Var name in the
        // graph address. Canonicalize it without changing the stored symbol.
        return expression.variables.find(v=>{
          const name=v.node.children.flatMap(field=>/^(items|chunks)$/i.test(field.tag)?field.children:[field])
            .find(field=>field.attrs.name?.toLowerCase()==="name")?.text;
          const normalize=(value:string)=>value.toLowerCase().replace(/[^a-z0-9]+/g,"_").replace(/^_|_$/g,"");
          return [v.symbol,name].some(s=>s&&normalize(s)===wire.to_pin);
        })?.pin??wire.to_pin;
      };
      const missing=new Set<string>(), receipt=node.params.gh_stock_expression_missing;
      if(receipt?.kind==="String")try{
        const saved:unknown=JSON.parse(receipt.value);
        if(saved&&typeof saved==="object")for(const [pin,state] of Object.entries(saved)){
          if(state===JSON.stringify(inputs.filter(w=>wirePin(w)===pin).map(w=>[w.from_node,w.from_pin])))missing.add(pin);
        }
      }catch{/* Invalid archive provenance cannot create a wire. */}
      const literal=node.params.expression, slots=node.params.variable_slots;
      const variables=new Map<string,string>(), values=new Map<string,number>();
      if(slots?.kind==="String")try{
        const names:unknown=JSON.parse(slots.value);
        if(Array.isArray(names)&&names.length===expression.variables.length&&names.every(n=>typeof n==="string"))
          expression.variables.forEach(({pin,symbol},i)=>{if(names[i]!==symbol)variables.set(pin,names[i]);});
      }catch{/* Keep original variable identities. */}
      for(const {pin} of expression.variables){
        const value=node.params[pin];
        if((value?.kind==="Float"||value?.kind==="Int")&&Number.isFinite(value.value))values.set(pin,value.value);
      }
      return stockExpressionArchiveXml(expression,index,deterministicGuid(`node:${node.id}`),node.position,
        (pin,dir)=>expressionGuid(node.id,pin,dir),pin=>inputs.filter(w=>wirePin(w)===pin).map(sourceGuid),missing,
        literal?.kind==="String"&&literal.value!==expression.formula?literal.value:undefined,variables,values);
    }
    const rotation=rotations.get(node.id);
    if(rotation){
      const inputs=rotateInputs.get(node.id)??[];
      const missing=new Set<string>(), raw=node.params.gh_stock_rotate3d_missing;
      if(raw?.kind==="String")try{
        const saved:unknown=JSON.parse(raw.value);
        if(saved&&typeof saved==="object")for(const [pin,state] of Object.entries(saved)){
          if(state===rotate3dWireState(inputs.filter(w=>w.to_pin===pin)))missing.add(pin);
        }
      }catch{/* An invalid archive receipt does not author an edge. */}
      return stockRotate3DXml(rotation,index,deterministicGuid(`node:${node.id}`),node.position,
        (pin,dir)=>rotateGuid(node.id,pin,dir),pin=>inputs.filter(w=>w.to_pin===pin).map(sourceGuid),missing,
        node.kind===STOCK_ROTATE3D_EXPORT?rotate3dEdits(node):undefined);
    }
    const deconstruct = deconstructs.get(node.id);
    if (deconstruct) {
      const missing = node.params.gh_stock_deconstruct_point_missing;
      return stockDeconstructPointXml(deconstruct.archive,index,deterministicGuid(`node:${node.id}`),node.position,
        (pin,direction)=>deconstructGuid(node.id,pin,direction),
        pin=>deconstruct.inputs.filter(w=>w.to_pin===pin).map(sourceGuid),
        missing?.kind==="String" && missing.value===deconstructPointSourceState(deconstruct.inputs),deconstruct.edited);
    }
    const stockBoolean = stockBooleans.get(node.id);
    if (stockBoolean) {
      const inputs = booleanInputs.get(node.id) ?? [];
      const missing = node.params.gh_stock_boolean_missing;
      const value = node.kind === STOCK_BOOLEAN_RELAY ? node.params.value : undefined;
      return stockBooleanArchiveXml(stockBoolean,index,booleanGuid(node.id),node.position,inputs.map(sourceGuid),
        missing?.kind === "String" && missing.value === stockBooleanWireState(inputs),
        value?.kind === "Bool" ? value.value : undefined);
    }
    const stockBooleanToggle = stockBooleanToggles.get(node.id);
    if (stockBooleanToggle) {
      const value = node.params.value;
      return stockBooleanArchiveXml(stockBooleanToggle,index,booleanGuid(node.id),node.position,[],false,
        value?.kind === "Bool" ? value.value : undefined,"toggle");
    }
    const stockPoint = stockPoints.get(node.id);
    if (stockPoint) {
      const inputs = stockPoint.inputs.filter(w => w.to_pin === "vec");
      const missing = node.params.gh_stock_point_missing;
      return stockPointArchiveXml(stockPoint.archive, index, deterministicGuid(`node:${node.id}`), node.position,
        inputs.map(sourceGuid), missing?.kind === "String" && missing.value === stockPointSourceState(inputs), stockPoint.edited);
    }
    const negative = negatives.get(node.id);
    if (negative) return stockNegativeXml(negative, index, deterministicGuid(`node:${node.id}`), node,
      negativeInputs.get(node.id) ?? [], (pin, output) => negativeGuid(node.id, pin, output),
      pin => (negativeInputs.get(node.id) ?? []).filter(w => w.to_pin === pin).map(sourceGuid));
    const stream = streamArchives.get(node.id);
    const tree = treeArchives.get(node.id);
    if (tree) return stockTreeXml(tree, index, deterministicGuid(`node:${node.id}`),
      original => treePortGuid(node.id, original),
      graph.wires.filter(wire => wire.to_node === node.id).map(sourceGuid));
    if (stream) return stockStreamXml(stream, index, deterministicGuid(`node:${node.id}`), node.position,
      original => streamPortGuid(node.id, original),
      pin => graph.wires.filter(wire => wire.to_node === node.id && wire.to_pin === pin).map(sourceGuid));
    const arc = arcArchives.get(node.id);
    if (arc) {
      const missing = node.params.gh_stock_arc_missing_inputs;
      return stockArcArchiveXml(arc, index, deterministicGuid(`node:${node.id}`), node.position,
        (pin, dir) => arcPortGuid(node.id, pin, dir),
        pin => graph.wires.filter(wire => wire.to_node === node.id && wire.to_pin === pin).map(sourceGuid),
        stockArcMissingInputs(missing?.kind === "String" ? missing.value : undefined));
    }
    const mapper=mapperArchives.get(node.id);
    if (mapper) return stockGraphMapperXml(mapper, index, deterministicGuid(`node:${node.id}`), node.position,
      graph.wires.filter(wire=>wire.to_node===node.id && wire.to_pin==="graph_mapper").map(sourceGuid));
    const panel = panelArchives.get(node.id);
    return panel ? stockPanelXml(panel, index, deterministicGuid(`node:${node.id}`), node.params.user_text,
      graph.wires.filter(wire => wire.to_node === node.id).map(sourceGuid),
      node.params.gh_panel_unresolved_count, node.params.gh_panel_unresolved_sources, node.params.gh_panel_unresolved_consumer)
      : buildNodeChunk(node, index, graph.wires, sourceGuid, points.get(node.id), lofts.modes.get(node.id),
        literalStepsKinds.get(node.id), ranges.expressions.get(node.id), trig.plans.get(node.id), divideDomain2SliderIds.get(node.id));
  });
  const mappedCount = graph.nodes.filter(node =>
    lofts.modes.has(node.id) || (TOMO3D_TO_GH_COMPONENT[node.kind] !== undefined && !points.get(node.id)?.unresolved)).length;

  const documentHeader =
    `<chunk name="DocumentHeader"><items count="2">` +
    guidItem("DocumentID", deterministicGuid(`document:${documentName || "openrhino_blueprint"}`)) +
    stringItem("Name", title) +
    `</items></chunk>`;

  const definitionObjects =
    `<chunk name="DefinitionObjects"><items count="1">` +
    `<item name="ObjectCount" type_name="gh_int32" type_code="3">${graph.nodes.length}</item>` +
    `</items><chunks count="${nodeChunks.length}">${nodeChunks.join("")}</chunks></chunk>`;

  const definition =
    `<chunk name="Definition"><items count="2">` +
    `<item name="plugin_version" type_name="gh_string" type_code="10">1.0.0008</item>` +
    `<item name="DocumentHeader" type_name="gh_string" type_code="10">TOMO3D Bidirectional GHX</item>` +
    `</items><chunks count="2">${documentHeader}${definitionObjects}</chunks></chunk>`;

  const xml =
    `<?xml version="1.0" encoding="utf-8" standalone="yes"?>` +
    `<Archive name="Root"><items count="1">` +
    `<item name="ArchiveVersion" type_name="gh_version" type_code="80"><Major>0</Major><Minor>2</Minor><Revision>2</Revision></item>` +
    `</items><chunks count="1">${definition}</chunks></Archive>`;

  return {
    xml,
    nodeCount: graph.nodes.length,
    wireCount: graph.wires.length,
    mappedCount,
    filename: `${sanitizeFilename(title)}.ghx`,
  };
}

export function downloadBlueprintGhx(
  graph: BlueprintGraph,
  options: { title?: string } = {},
): GhxExportResult {
  const result = exportBlueprintToGhx(graph, options);
  if (typeof document !== "undefined" && typeof URL !== "undefined" && typeof URL.createObjectURL === "function") {
    const blob = new Blob([result.xml], { type: "application/xml" });
    const url = URL.createObjectURL(blob);
    const anchor = document.createElement("a");
    anchor.href = url;
    anchor.download = result.filename;
    anchor.rel = "noopener";
    anchor.click();
    if (typeof URL.revokeObjectURL === "function") URL.revokeObjectURL(url);
  }
  return result;
}

/** Export notices for the GHX button and command, without exposing stored geometry. */
export function ghxCurveNotice(graph: BlueprintGraph, zh: boolean): string | null {
  const notices: string[] = [];
  const hasPoints = graph.nodes.some(node => {
    const points = node.params.points_json;
    return node.kind === "curve.polyline" && points?.kind === "String" && /\[\s*\[/.test(points.value);
  });
  if (hasPoints) notices.push(zh
    ? "GHX 不包含已存的曲线坐标。请另用「保存」保留原生项目（.tomo3d.json）。"
    : "GHX omits stored curve coordinates. Use Save to keep them in the native project (.tomo3d.json).");
  if (graph.nodes.some(node => node.kind === "solid.box" || node.kind === "solid.sphere" || node.kind === "transform.move")) notices.push(zh
    ? "TOMO3D 可重读 Box 尺寸和中心、Sphere 半径/中心/分段数及 Move 位移。GHX 不包含所有参数，尚未验证 Rhino/Grasshopper 原生兼容性。请保留 .orbp 以保存完整蓝图。"
    : "TOMO3D can reopen Box dimensions and center, Sphere radius, center and segments, and Move offsets. GHX does not preserve all parameters, and Rhino/Grasshopper compatibility has not been verified. Keep an .orbp to preserve the full blueprint.");
  if (graph.nodes.some(node => isSliderParameter(node.kind) && sliderState(node).expanded)) notices.push(zh
    ? "滑块当前值越过设定范围时，GHX 会扩展导出范围来保留当前值和几何；原范围请保存在 .orbp。"
    : "GHX widens slider limits when needed to keep the current value and geometry. Keep an .orbp to preserve the original limits.");
  if (graph.nodes.some(node => isSliderParameter(node.kind) && sliderState(node).changedArchivedAccuracy)) notices.push(zh
    ? "已改值或范围的导入滑块按当前整数或浮点模式导出，不套用原奇偶约束或精度。原设置保留在 .orbp。"
    : "Imported sliders with edited values or limits export using the current Integer or Float mode without the original parity or precision settings. Keep an .orbp to retain those settings.");
  if (graph.nodes.some(node => isNumberParameter(node.kind) || node.kind === "input.int_literal")) notices.push(zh
    ? "GHX 保留 Number 和 Number List 的值。单个值若未接入可识别的输入，重读时可能只保留原始数据；尚不支持整数常量往返，也未验证 Rhino/Grasshopper 原生兼容性。请保留 .orbp。"
    : "GHX keeps Number and Number List values. A single value without a recognized input connection may reopen as raw data; Integer literals do not round-trip. Rhino/Grasshopper compatibility has not been verified. Keep an .orbp.");
  if (graph.nodes.some(node => node.kind === "input.float_tree")) notices.push(zh
    ? "GHX 可在 TOMO3D 中重读数字树；含负索引或零段的路径在外部 Number 中使用独立占位分支。树运算及完整蓝图请保留 .orbp。"
    : "TOMO3D can reopen Number Trees from GHX. Paths with negative indices or no segments use separate surrogate stock branches externally. Keep an .orbp for tree operators and the complete blueprint.");
  if (graph.nodes.some(node => DOMAIN_PORTS.has(node.kind))) notices.push(zh
    ? "TOMO3D 可重读受支持的带方向 Domain 端点和活动 Range 连线。未验证 Rhino/Grasshopper 原生兼容性，请保留 .orbp 以保存完整蓝图。"
    : "TOMO3D can reopen supported oriented Domain endpoints and live Range connections. Rhino/Grasshopper compatibility has not been verified; keep an .orbp to preserve the full blueprint.");
  if (graph.nodes.some(node => CURVE_PORTS.has(node.kind))) notices.push(zh
    ? "TOMO3D 可重读直线端点、XY 圆的圆心和半径，以及受支持的活动连线。未验证 Rhino/Grasshopper 原生兼容性，请保留 .orbp。"
    : "TOMO3D can reopen Line endpoints, XY Circle centers and radii, and supported live wires. Rhino/Grasshopper compatibility has not been verified; keep an .orbp.");
  if (graph.nodes.some(node => node.kind === "solid.pipe")) notices.push(zh
    ? "TOMO3D 可重读平盖管道的半径及受支持的活动连线。未验证 Rhino/Grasshopper 原生兼容性；请保留 .orbp。"
    : "TOMO3D can reopen flat-capped Pipe radii and supported live wires. Rhino/Grasshopper compatibility has not been verified. Keep an .orbp.");
  if (graph.nodes.some(node => node.kind === "nurbs.loft")) notices.push(zh
    ? "GHX 可重读由按序直线截面组成的均匀放样，以及两截面的弦长放样。其它放样变体和完整蓝图请保留 .orbp；未验证外部 Rhino/Grasshopper 原生兼容性。"
    : "TOMO3D can reopen uniform Loft from ordered line sections and two-section chord-length Loft. Keep an .orbp for other variants and the full graph; Rhino/Grasshopper compatibility has not been verified.");
  if (graph.nodes.some(node => node.kind === "input.vec3")) notices.push(zh
    ? "TOMO3D 可重读 Point 的标量坐标；接线的坐标改用 Construct Point 插口保存。未验证外部 Rhino/Grasshopper 兼容性；请保留 .orbp。"
    : "TOMO3D can reopen scalar Point coordinates; wired coordinates use Construct Point sockets. External Rhino/Grasshopper compatibility has not been verified. Keep an .orbp.");
  if (graph.nodes.some(node => node.kind === "math.make_vec3")) notices.push(zh
    ? "TOMO3D 可重读 Construct Point 标量坐标、Unit 标量因子及活动连线。GHX 不保留嵌入坐标列表或原始未解析因子数据；未验证原生 Rhino/Grasshopper 兼容性，请保留 .orbp。"
    : "TOMO3D can reopen scalar Construct Point coordinates, scalar Unit factors and live wires. GHX does not preserve embedded coordinate lists or original unresolved factor data. Rhino/Grasshopper compatibility has not been verified. Keep an .orbp.");
  return notices.join(" ") || null;
}
