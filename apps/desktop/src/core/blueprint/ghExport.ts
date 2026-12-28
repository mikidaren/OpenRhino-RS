import type { BlueprintGraph, NodeInstance, PinValue } from "../../types/blueprint";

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
const isNumberParameter = (kind: string) => kind === "input.float_literal" || kind === "input.float_list";

export const TOMO3D_TO_GH_COMPONENT: Readonly<Record<string, { name: string; nickname: string; guid: string }>> =
  Object.freeze({
    "input.float_slider": ghComponent("Number Slider", "Slider"),
    "input.int_slider": ghComponent("Number Slider", "Slider"),
    "input.float_literal": GH_NUMBER,
    "input.float_list": GH_NUMBER,
    "list.length": { name: "List Length", nickname: "Lng", guid: "1817fd29-20ae-4503-b542-f0fb651e67d7" },
    "input.vec3": ghComponent("Point", "Pt"),
    "math.add": ghComponent("Addition", "A+B"),
    "math.sub": ghComponent("Subtraction", "A-B"),
    "math.mul": ghComponent("Multiplication", "A*B"),
    "math.div": ghComponent("Division", "A/B"),
    "math.pow": ghComponent("Power", "Pow"),
    "math.sin_cos": ghComponent("Sine", "Sin"),
    "math.remap": ghComponent("Remap Numbers", "Remap"),
    "math.clamp": ghComponent("Clamp", "Clamp"),
    "math.make_vec3": ghComponent("Construct Point", "Pt"),
    "math.break_vec3": ghComponent("Deconstruct", "Decon"),
    "curve.line": ghComponent("Line", "Line"),
    "curve.circle": ghComponent("Circle", "Circle"),
    "curve.rectangle": ghComponent("Rectangle", "Rect"),
    "curve.polygon": ghComponent("Polygon", "Poly"),
    "curve.arc": ghComponent("Arc", "Arc"),
    "curve.polyline": ghComponent("PolyLine", "PLine"),
    "solid.box": ghComponent("Box", "Box"),
    "solid.sphere": ghComponent("Sphere", "Sphere"),
    "solid.cylinder": ghComponent("Cylinder", "Cyl"),
    "solid.cone": ghComponent("Cone", "Cone"),
    "solid.torus": ghComponent("Torus", "Torus"),
    "solid.extrude": ghComponent("Extrude", "Extrude"),
    "solid.revolve": ghComponent("Revolve", "Revolve"),
    "solid.pipe": ghComponent("Pipe", "Pipe"),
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
    if (kind === "Int" && (!Number.isInteger(numeric) || numeric < -2147483648 || numeric > 2147483647)) return fallback;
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

function guidItem(name: string, guid: string): string {
  return `<item name="${name}" type_name="gh_guid" type_code="9">${guid}</item>`;
}

function stringItem(name: string, value: string): string {
  return `<item name="${name}" type_name="gh_string" type_code="10">${escapeXml(value)}</item>`;
}

// ---------------------------------------------------------------------------
// Node chunk builders
// ---------------------------------------------------------------------------

function buildSliderChunk(node: NodeInstance): string {
  const isInt = node.kind === "input.int_slider";
  const typeName = isInt ? "gh_int32" : "gh_double";
  // GH_IO.GH_Types.gh_double is 6 (Int remains gh_int32, code 3).
  const typeCode = isInt ? 3 : 6;
  const kind = isInt ? "Int" : "Float";
  const value = pinNumber(node.params["value"], 0, kind);
  const min = pinNumber(node.params["min"], 0, kind);
  const max = pinNumber(node.params["max"], 1, kind);
  const item = (name: string, amount: number): string =>
    `<item name="${name}" type_name="${typeName}" type_code="${typeCode}">${amount}</item>`;
  return `<chunk name="Slider"><items count="3">${item("Value", value)}${item("Min", min)}${item("Max", max)}</items></chunk>`;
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

function buildNumberParameterChunk(node: NodeInstance): string {
  const scalar = node.params.value;
  const list = node.params.values;
  const values = node.kind === "input.float_literal" ? [scalar?.kind === "Float" ? scalar.value : 0]
    : list?.kind === "FloatList" ? list.value : [];
  const items = values.map((value, index) =>
    `<chunk name="Item" index="${index}"><items count="1"><item name="number" type_name="gh_double" type_code="6">${Object.is(value, -0) ? "-0" : value}</item></items></chunk>`);
  const count = (length: number) => `<item name="Count" type_name="gh_int32" type_code="3">${length}</item>`;
  const path = numberBranchPath(node.params.gh_number_persistent);
  return `<chunk name="PersistentData"><items count="1">${count(1)}</items><chunks count="1">` +
    `<chunk name="Branch" index="0"><items count="2">${stringItem("Path", path)}${count(items.length)}</items>` +
    `<chunks count="${items.length}">${items.join("")}</chunks></chunk></chunks></chunk>`;
}

// These named literals are understood by TOMO3D's GHX reader. Wires
// remain the input source for connected pins.
function buildGeometryLiteralItems(node: NodeInstance): string[] {
  const items: string[] = [];
  const append = (name: string, value: number) => {
    items.push(`<item name="${name}" type_name="gh_double" type_code="6">${value}</item>`);
  };
  const number = (key: string) => {
    const pin = node.params[key];
    if ((pin?.kind === "Float" || pin?.kind === "Int") && Number.isFinite(pin.value)) append(key, pin.value);
  };
  const vector = (key: string, prefix: string) => {
    const pin = node.params[key];
    if (pin?.kind !== "Vec3") return;
    const { x, y, z } = pin.value;
    if ([x, y, z].every(Number.isFinite)) {
      append(prefix + "X", x);
      append(prefix + "Y", y);
      append(prefix + "Z", z);
    }
  };
  switch (node.kind) {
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

function buildNodeChunk(
  node: NodeInstance, index: number, wires: BlueprintGraph["wires"], numberIds: ReadonlySet<string>,
): string {
  const component = componentFor(node.kind);
  const literals = buildGeometryLiteralItems(node);
  const instanceGuid = deterministicGuid(`node:${node.id}`);
  const [x, y] = node.position;
  const outgoing = wires.filter((wire) => wire.from_node === node.id);
  const incoming = wires.filter((wire) => wire.to_node === node.id);

  const chunks: string[] = [
    `<chunk name="Attributes"><items count="1"><item name="Pivot" type_name="gh_drawing_pointf" type_code="31"><X>${x}</X><Y>${y}</Y></item></items></chunk>`,
  ];
  if (node.kind === "input.float_slider" || node.kind === "input.int_slider") chunks.push(buildSliderChunk(node));

  // A stock standalone Number has no separate param_output records: its
  // Container InstanceGuid is the common source of all fan-out wires.
  if (numberIds.has(node.id)) chunks.push(buildNumberParameterChunk(node));
  else outgoing.forEach((wire, wireIndex) => {
    chunks.push(
      `<chunk name="param_output" index="${wireIndex}"><items count="2">${guidItem("InstanceGuid", paramGuid(wire.id, "out"))}${stringItem("Name", wire.from_pin)}</items></chunk>`,
    );
  });
  incoming.forEach((wire, wireIndex) => {
    chunks.push(
      `<chunk name="param_input" index="${wireIndex}"><items count="3">${guidItem("InstanceGuid", paramGuid(wire.id, "in"))}${stringItem("Name", wire.to_pin)}${guidItem("Source", numberIds.has(wire.from_node) ? deterministicGuid(`node:${wire.from_node}`) : paramGuid(wire.id, "out"))}</items></chunk>`,
    );
  });

  return (
    `<chunk name="Object" index="${index}">` +
    `<items count="2">${guidItem("GUID", component.guid)}${stringItem("Name", component.name)}</items>` +
    `<chunks count="1"><chunk name="Container">` +
    `<items count="${3 + literals.length}">${guidItem("InstanceGuid", instanceGuid)}${stringItem("Name", component.name)}${stringItem("NickName", component.nickname)}${literals.join("")}</items>` +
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
  const numberIds = new Set(graph.nodes.filter(node => isNumberParameter(node.kind)).map(node => node.id));
  const nodeChunks = graph.nodes.map((node, index) => buildNodeChunk(node, index, graph.wires, numberIds));
  const mappedCount = graph.nodes.filter((node) => TOMO3D_TO_GH_COMPONENT[node.kind] !== undefined).length;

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
  if (graph.nodes.some(node => isNumberParameter(node.kind) || node.kind === "input.int_literal")) notices.push(zh
    ? "GHX 保留 Number 和 Number List 的值。单个值若未接入可识别的输入，重读时可能只保留原始数据；尚不支持整数常量往返，也未验证 Rhino/Grasshopper 原生兼容性。请保留 .orbp。"
    : "GHX keeps Number and Number List values. A single value without a recognized input connection may reopen as raw data; Integer literals do not round-trip. Rhino/Grasshopper compatibility has not been verified. Keep an .orbp.");
  return notices.join(" ") || null;
}
