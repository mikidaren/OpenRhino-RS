import { canInsertGuardrailExample,createGuardrailExample } from "../core/blueprint/guardrailExample";
import { nodeDiagnostics } from "../core/blueprint/nodeDiagnostics";
import { isLengthField, parseLengthDraft } from "../core/blueprint/lengthDraft";
import { isEmptyCurveSlot } from "../core/blueprint/fillCurveSlot";
import { connectSingleInput } from "../core/blueprint/connectSingleInput";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { flushSync } from "react-dom";
import {
  Copy,
  Eye,
  EyeOff,
  Flame,
  Hammer,
  LayoutGrid,
  Maximize,
  Minus,
  Play,
  Plus,
  Redo2,
  Save,
  Search,
  Undo2,
  Upload,
  X,
  ZoomIn,
  ZoomOut,
} from "lucide-react";
import type {
  BlueprintGraph,
  EvaluationResult,
  NodeCategory,
  NodeInstance,
  NodeSpec,
  PinDef,
  PinType,
  PinValue,
  Wire,
} from "../types/blueprint";
import { t } from "../i18n";
/* Q-23B: human-readability helpers (bilingual titles, capsule, data-flow,
   wire tooltips, DAG layout, minimap geometry). Pure TS, no DOM cost. */
import { buildNodeMenuSearch } from "../core/blueprint/nodeMenuSearch";
import {
  CAPSULE_STRIP_H,
  READABILITY_STRIP_H,
  SUBTITLE_STRIP_H,
  buildConnectedPinIndex,
  computeDataFlowHighlight,
  computeMinimapTransform,
  computeWheelZoom,
  dagHierarchicalLayout,
  describeWire,
  getMinimapViewportRect,
  getReadableNodeTitle,
  isGhUnmappedKind,
  isNodeInViewport,
  isWireInViewport,
  offsetMenuTitle,
  parameterSummary,
  panForMinimapPoint,
  rectsIntersect,
  semanticSubtitle,
  visibleWorldRect,
  worldToMinimapPoint,
} from "../core/blueprint/blueprintReadability";
/* The shared browser reader lazy-loads the runtime importer on file choice. */
import { readGrasshopperFile } from "../app/readGrasshopperFile";
import { ghImportNotice } from "../core/blueprint/ghImportNotice";

/* ------------------------------------------------------------------ */
/* Constants                                                           */
/* ------------------------------------------------------------------ */

/*
 * Node width. Driven by the X/Y/Z editors: each axis is its own row
 * (label · field · drag bar). With the 78px output column:
 *   248 - 2*10 (body pad) - 78 (outputs) = 150px for an input row
 *   150 - 17 (control indent) - 13 (label) - 8 (gaps) - 40 (bar)
 *   = 72px of visible width for every axis field — well past the 52px
 *   minimum, and still narrow enough that the 260px preset columns keep a
 *   clear gap between nodes.
 */
export const NODE_WIDTH = 248;
const HEADER_H = 36;
const BODY_PAD_TOP = 10;
const ROW_LINE_H = 23;

const CATEGORY_ORDER: NodeCategory[] = [
  "Event",
  "Flow",
  "Input",
  "Math",
  "Curve",
  "Solid",
  "Transform",
  "Output",
  "List",
  "SubD",
];

/* UE5-style flat category colours (also used for palette chip dots). */
const CATEGORY_COLORS: Record<NodeCategory, string> = {
  Event: "#991b1b",
  Flow: "#334155",
  Input: "#0f766e",
  Math: "#3730a3",
  Curve: "#0369a1",
  Solid: "#047857",
  Transform: "#6d28d9",
  Output: "#b45309",
  List: "#9333ea",
  SubD: "#0d9488",
};

/* Crisp left-to-right UE5 node-header gradients keyed by category. */
const CATEGORY_GRADIENTS: Record<NodeCategory, string> = {
  Event: "linear-gradient(90deg,#991b1b 0%,#7f1d1d 62%,#450a0a 100%)",
  Flow: "linear-gradient(90deg,#334155 0%,#1e293b 62%,#111827 100%)",
  Input: "linear-gradient(90deg,#0f766e 0%,#115e59 62%,#042f2e 100%)",
  Math: "linear-gradient(90deg,#3730a3 0%,#312e81 62%,#1e1b4b 100%)",
  Curve: "linear-gradient(90deg,#0369a1 0%,#075985 62%,#082f49 100%)",
  Solid: "linear-gradient(90deg,#047857 0%,#065f46 62%,#022c22 100%)",
  Transform: "linear-gradient(90deg,#6d28d9 0%,#5b21b6 62%,#2e1065 100%)",
  Output: "linear-gradient(90deg,#b45309 0%,#92400e 62%,#451a03 100%)",
  List: "linear-gradient(90deg,#9333ea 0%,#6b21a8 62%,#3b0764 100%)",
  SubD: "linear-gradient(90deg,#0d9488 0%,#115e59 62%,#042f2e 100%)",
};

const PIN_COLORS: Record<PinType, string> = {
  Exec: "#f5f7fa",
  Float: "#6cd96c",
  Int: "#38d9c0",
  Bool: "#e04646",
  String: "#e066c4",
  Vec3: "#f0c438",
  Plane: "#8c7ae6",
  Curve: "#3dc1f5",
  Geometry: "#ff8c38",
  FloatList: "#b388ff",
  CurveList: "#b388ff",
  GeometryList: "#b388ff",
  Vec3List: "#b388ff",
};

// Payload styling only. List-valued inputs still take a single incoming wire.
const LIST_TYPES: PinType[] = ["FloatList", "CurveList", "GeometryList", "Vec3List"];

/* ------------------------------------------------------------------ */
/* P-3.5B: Grasshopper ribbon + quick search + preview helpers          */
/* ------------------------------------------------------------------ */

interface GhRibbonTab {
  id: string;
  label: string;
  labelZh: string;
  categories: NodeCategory[];
  research?: boolean;
}

/* Classic Grasshopper ribbon tabs mapped onto the blueprint catalog. */
const GH_RIBBON_TABS: GhRibbonTab[] = [
  { id: "Params", label: "Params", labelZh: "参数", categories: ["Input"] },
  { id: "Maths", label: "Maths", labelZh: "数学", categories: ["Math"] },
  { id: "Sets", label: "Sets", labelZh: "列表", categories: ["List"] },
  { id: "Curve", label: "Curve", labelZh: "曲线", categories: ["Curve"] },
  { id: "Surface", label: "Surface", labelZh: "实体/面", categories: ["Solid"] },
  { id: "SubD", label: "SubD", labelZh: "细分", categories: ["SubD"] },
  { id: "Transform", label: "Transform", labelZh: "变换", categories: ["Transform"] },
  { id: "Research", label: "Research", labelZh: "科研", categories: [], research: true },
];

/* The 9 official research plugins ship many kinds; match by kind segment. */
const RESEARCH_PLUGIN_PREFIXES = [
  "una",
  "vga",
  "syntax",
  "solar",
  "wind",
  "svf",
  "egress",
  "core_floorplan",
  "parking",
  "truss",
  "funicular",
  "topo_opt",
  "sabine",
  "auditorium",
  "concert_hall",
  "walkshed",
  "tod",
  "kinetic_origami",
  "robotic",
  "social_force",
  "fruin",
  "transit_concourse",
  "stadium",
];

function isResearchNodeSpec(spec: NodeSpec): boolean {
  const kind = spec.kind.toLowerCase();
  return RESEARCH_PLUGIN_PREFIXES.some(
    (prefix) =>
      kind === prefix ||
      kind.startsWith(`${prefix}.`) ||
      kind.startsWith(`${prefix}_`) ||
      kind.startsWith(`${prefix}-`) ||
      kind.includes(`.${prefix}.`) ||
      kind.includes(`_${prefix}_`),
  );
}

function specMatchesRibbonTab(spec: NodeSpec, tab: GhRibbonTab): boolean {
  if (tab.research) return isResearchNodeSpec(spec);
  return tab.categories.includes(spec.category);
}

/** Compact "inputs → outputs" pin summary for ribbon/quick-search tooltips. */
function specPinSummary(spec: NodeSpec): string {
  const ins = spec.inputs.map((p) => `${p.name}:${p.pin_type}`).join(", ") || "∅";
  const outs = spec.outputs.map((p) => `${p.name}:${p.pin_type}`).join(", ") || "∅";
  return `${ins} → ${outs}`;
}

const PREVIEW_PIN_TYPES: PinType[] = ["Geometry", "GeometryList", "Curve", "CurveList"];

/** P-3.5B: nodes whose output can preview in the 3D viewport. */
function supportsViewportPreview(spec: NodeSpec | undefined): boolean {
  if (!spec) return false;
  if (spec.kind.startsWith("event.") || spec.kind.startsWith("output.")) return false;
  return spec.outputs.some((p) => PREVIEW_PIN_TYPES.includes(p.pin_type));
}

/** node.preview is owned by P-3.5A; read/write it defensively until typed. */
type PreviewableNode = NodeInstance & { preview?: boolean };


/* ------------------------------------------------------------------ */
/* Helpers                                                             */
/* ------------------------------------------------------------------ */

function uid(prefix: string): string {
  const rand =
    typeof crypto !== "undefined" && "randomUUID" in crypto
      ? crypto.randomUUID().slice(0, 8)
      : Math.random().toString(36).slice(2, 10);
  return `${prefix}_${rand}`;
}

function cloneValue(v: PinValue): PinValue {
  return JSON.parse(JSON.stringify(v)) as PinValue;
}

/* ------------------------------------------------------------------ */
/* Undo / redo history (Ctrl+Z / Ctrl+Y) + node duplicate (Ctrl+D)     */
/* ------------------------------------------------------------------ */

export const BLUEPRINT_HISTORY_LIMIT = 50;

export interface BlueprintHistoryState {
  past: BlueprintGraph[];
  future: BlueprintGraph[];
}

export function createBlueprintHistory(): BlueprintHistoryState {
  return { past: [], future: [] };
}

export function cloneBlueprintGraph(graph: BlueprintGraph): BlueprintGraph {
  return JSON.parse(JSON.stringify(graph)) as BlueprintGraph;
}

/** Push a pre-change snapshot; clears redo, capped at 50 snapshots. */
export function pushBlueprintSnapshot(
  history: BlueprintHistoryState,
  snapshot: BlueprintGraph,
): BlueprintHistoryState {
  const past = [...history.past, cloneBlueprintGraph(snapshot)].slice(
    -BLUEPRINT_HISTORY_LIMIT,
  );
  return { past, future: [] };
}

/**
 * Pop the newest past snapshot as the new current graph, pushing the
 * outgoing graph onto the redo stack. No-op (same history reference)
 * when there is nothing to undo.
 */
export function undoBlueprintSnapshot(
  history: BlueprintHistoryState,
  currentGraph: BlueprintGraph,
): { history: BlueprintHistoryState; graph: BlueprintGraph } {
  if (history.past.length === 0) return { history, graph: currentGraph };
  const previous = history.past[history.past.length - 1] as BlueprintGraph;
  const nextHistory: BlueprintHistoryState = {
    past: history.past.slice(0, -1),
    future: [cloneBlueprintGraph(currentGraph), ...history.future].slice(
      0,
      BLUEPRINT_HISTORY_LIMIT,
    ),
  };
  return { history: nextHistory, graph: cloneBlueprintGraph(previous) };
}

/** Mirror of undoBlueprintSnapshot for the redo stack. */
export function redoBlueprintSnapshot(
  history: BlueprintHistoryState,
  currentGraph: BlueprintGraph,
): { history: BlueprintHistoryState; graph: BlueprintGraph } {
  if (history.future.length === 0) return { history, graph: currentGraph };
  const next = history.future[0] as BlueprintGraph;
  const nextHistory: BlueprintHistoryState = {
    past: [...history.past, cloneBlueprintGraph(currentGraph)].slice(
      -BLUEPRINT_HISTORY_LIMIT,
    ),
    future: history.future.slice(1),
  };
  return { history: nextHistory, graph: cloneBlueprintGraph(next) };
}

/** Clone a node (deep-copied params) offset by (+28, +28). */
export function duplicateBlueprintNode(
  graph: BlueprintGraph,
  nodeId: string,
  newNodeId: string = uid("node"),
): { graph: BlueprintGraph; nodeId: string | null } {
  const source = graph.nodes.find((n) => n.id === nodeId);
  if (!source) return { graph, nodeId: null };
  const copy: NodeInstance = {
    id: newNodeId,
    kind: source.kind,
    position: [source.position[0] + 28, source.position[1] + 28],
    params: JSON.parse(JSON.stringify(source.params)) as Record<string, PinValue>,
    label: source.label,
  };
  return {
    graph: { ...graph, nodes: [...graph.nodes, copy] },
    nodeId: newNodeId,
  };
}

/* ------------------------------------------------------------------ */
/* Q-14B: UE comment groups, multi-node align + fit transforms (pure)  */
/* ------------------------------------------------------------------ */

export interface BlueprintCommentGroup {
  id: string;
  label: string;
  nodeIds: string[];
  x: number;
  y: number;
  width: number;
  height: number;
  color: string;
}

export type BlueprintAlignMode =
  | "left"
  | "top"
  | "right"
  | "bottom"
  | "center-h"
  | "center-v"
  | "distribute"
  | "distribute-h"
  | "distribute-v"
  | "distribute-horizontal"
  | "distribute-vertical";

export type AlignMode = BlueprintAlignMode;

export type NodeHeightMap = ReadonlyMap<string, number> | Record<string, number>;

export interface BlueprintFitTransform {
  x: number;
  y: number;
  panX: number;
  panY: number;
  zoom: number;
  scale: number;
}

export interface NodePositionLike {
  id: string;
  position: [number, number];
  params?: Record<string, PinValue>;
}

/** Rough rendered height of a node when no spec/graph height is available. */
export function estimatedNodeHeight(node: NodePositionLike): number {
  const rows = node.params ? Math.max(2, Object.keys(node.params).length) : 3;
  /* Q-23B: every node now also renders the subtitle + capsule strip. */
  return HEADER_H + READABILITY_STRIP_H + BODY_PAD_TOP + rows * 41 + BODY_PAD_TOP;
}

function heightOfNode(
  node: NodePositionLike,
  heights?: NodeHeightMap,
  nodeWidth = NODE_WIDTH,
): number {
  void nodeWidth;
  if (heights) {
    const v = heights instanceof Map
      ? heights.get(node.id)
      : (heights as Record<string, number>)[node.id];
    if (typeof v === "number" && Number.isFinite(v) && v > 0) return v;
  }
  return estimatedNodeHeight(node);
}

function normalizeAlignMode(mode: string): string {
  const m = mode.trim().toLowerCase().replace(/_/g, "-");
  if (m === "align-left" || m === "left-align") return "left";
  if (m === "align-top" || m === "top-align") return "top";
  if (m === "align-right" || m === "right-align") return "right";
  if (m === "align-bottom" || m === "bottom-align") return "bottom";
  if (m === "distribute" || m === "distribute-h" || m === "distribute-horizontal" || m === "horizontal") return "distribute-h";
  if (m === "distribute-v" || m === "distribute-vertical" || m === "vertical") return "distribute-v";
  if (m === "center-h" || m === "center-horizontal" || m === "centre-h") return "center-h";
  if (m === "center-v" || m === "center-vertical" || m === "centre-v") return "center-v";
  return m;
}

/**
 * Wrap the selected nodes in a UE-style comment-box frame. Bounds pad the
 * member nodes by `padding` px with a label header band above them.
 * Returns null when none of `ids` matches a node.
 */
export function createCommentGroupFromNodes<T extends NodePositionLike>(
  nodes: readonly T[],
  ids: Iterable<string>,
  labelOrOptions?: string | { label?: string; id?: string; color?: string; padding?: number; heights?: NodeHeightMap; nodeWidth?: number },
  maybeOptions?: { id?: string; color?: string; padding?: number; heights?: NodeHeightMap; nodeWidth?: number },
): BlueprintCommentGroup | null {
  const options = (typeof labelOrOptions === "object" && labelOrOptions !== null ? labelOrOptions : maybeOptions) ?? {};
  const label =
    (typeof labelOrOptions === "string" ? labelOrOptions : labelOrOptions?.label) ?? "Comment";
  const idSet = new Set(ids);
  const members = nodes.filter((n) => idSet.has(n.id));
  if (members.length === 0) return null;
  const nodeWidth = options.nodeWidth ?? NODE_WIDTH;
  const padding = options.padding ?? 16;
  const header = 28;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const n of members) {
    minX = Math.min(minX, n.position[0]);
    minY = Math.min(minY, n.position[1]);
    maxX = Math.max(maxX, n.position[0] + nodeWidth);
    maxY = Math.max(maxY, n.position[1] + heightOfNode(n, options.heights, nodeWidth));
  }
  if (![minX, minY, maxX, maxY].every(Number.isFinite)) return null;
  const x = minX - padding;
  const y = minY - padding - header;
  return {
    id: options.id ?? uid("group"),
    label: label.trim() || "Comment",
    nodeIds: members.map((n) => n.id),
    x,
    y,
    width: maxX - x + padding,
    height: maxY - y + padding,
    color: options.color ?? "#f0c438",
  };
}

/**
 * Return a copy of `nodes` with the selected nodes aligned/distributed.
 * Modes: "left" | "top" | "right" | "bottom" | "center-h" | "center-v" |
 * "distribute" (horizontal) | "distribute-h" | "distribute-v"
 * (aliases such as "align-left" / "distribute-horizontal" also accepted).
 * Distribution needs >= 3 selected nodes and keeps the endpoints fixed.
 * Unselected nodes and unknown ids/modes are left untouched.
 */
export function alignNodesPositions<T extends NodePositionLike>(
  nodes: readonly T[],
  ids: Iterable<string>,
  mode: BlueprintAlignMode | string,
): T[] {
  const result = nodes.slice();
  const idSet = new Set(ids);
  const selected = nodes.filter((n) => idSet.has(n.id));
  if (selected.length < 2) return result;
  const positions = new Map<string, [number, number]>(selected.map((n) => [n.id, [n.position[0], n.position[1]]]));
  const setPos = (id: string, x: number, y: number) => positions.set(id, [x, y]);
  const m = normalizeAlignMode(mode);
  if (m === "left") {
    const tx = Math.min(...selected.map((n) => n.position[0]));
    for (const n of selected) setPos(n.id, tx, n.position[1]);
  } else if (m === "top") {
    const ty = Math.min(...selected.map((n) => n.position[1]));
    for (const n of selected) setPos(n.id, n.position[0], ty);
  } else if (m === "right") {
    const tx = Math.max(...selected.map((n) => n.position[0] + NODE_WIDTH)) - NODE_WIDTH;
    for (const n of selected) setPos(n.id, tx, n.position[1]);
  } else if (m === "bottom") {
    const tb = Math.max(...selected.map((n) => n.position[1] + estimatedNodeHeight(n)));
    for (const n of selected) setPos(n.id, n.position[0], tb - estimatedNodeHeight(n));
  } else if (m === "center-h") {
    const c = (Math.min(...selected.map((n) => n.position[0])) + Math.max(...selected.map((n) => n.position[0] + NODE_WIDTH))) / 2;
    for (const n of selected) setPos(n.id, c - NODE_WIDTH / 2, n.position[1]);
  } else if (m === "center-v") {
    const c = (Math.min(...selected.map((n) => n.position[1])) + Math.max(...selected.map((n) => n.position[1] + estimatedNodeHeight(n)))) / 2;
    for (const n of selected) setPos(n.id, n.position[0], c - estimatedNodeHeight(n) / 2);
  } else if (m === "distribute-h" || m === "distribute-v") {
    if (selected.length >= 3) {
      const horizontal = m === "distribute-h";
      const sorted = [...selected].sort((a, b) =>
        horizontal ? a.position[0] - b.position[0] || a.position[1] - b.position[1] : a.position[1] - b.position[1] || a.position[0] - b.position[0]);
      const first = sorted[0] as T;
      const last = sorted[sorted.length - 1] as T;
      const start = horizontal ? first.position[0] : first.position[1];
      const end = horizontal ? last.position[0] : last.position[1];
      sorted.forEach((n, i) => {
        const v = start + ((end - start) * i) / (sorted.length - 1);
        if (horizontal) setPos(n.id, v, n.position[1]);
        else setPos(n.id, n.position[0], v);
      });
    }
  } else {
    return result;
  }
  return result.map((n) => {
    const p = positions.get(n.id);
    return p ? { ...n, position: p } : n;
  });
}

/**
 * Pure fit-view transform centering all nodes in a viewport of
 * `viewportW` x `viewportH` with `padding` px margin, zoom clamped to
 * [minZoom, maxZoom] (defaults mirror the canvas Fit button).
 */
export function computeFitTransform<T extends NodePositionLike>(
  nodes: readonly T[],
  viewportW: number,
  viewportH: number,
  options?: { padding?: number; minZoom?: number; maxZoom?: number; nodeWidth?: number; heights?: NodeHeightMap },
): BlueprintFitTransform {
  const fallback: BlueprintFitTransform = { x: 42, y: 34, panX: 42, panY: 34, zoom: 0.92, scale: 0.92 };
  if (nodes.length === 0) return fallback;
  if (!Number.isFinite(viewportW) || !Number.isFinite(viewportH) || viewportW <= 0 || viewportH <= 0) return fallback;
  const nodeWidth = options?.nodeWidth ?? NODE_WIDTH;
  const pad = options?.padding ?? 40;
  const minZoom = options?.minZoom ?? 0.22;
  const maxZoom = options?.maxZoom ?? 1.05;
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  for (const n of nodes) {
    minX = Math.min(minX, n.position[0]);
    minY = Math.min(minY, n.position[1]);
    maxX = Math.max(maxX, n.position[0] + nodeWidth);
    maxY = Math.max(maxY, n.position[1] + heightOfNode(n, options?.heights, nodeWidth));
  }
  if (![minX, minY, maxX, maxY].every(Number.isFinite)) return fallback;
  const bw = Math.max(1, maxX - minX);
  const bh = Math.max(1, maxY - minY);
  const availW = Math.max(1, viewportW - pad * 2);
  const availH = Math.max(1, viewportH - pad * 2);
  const zoom = Math.min(maxZoom, Math.max(minZoom, Math.min(availW / bw, availH / bh)));
  const x = pad + (availW - bw * zoom) / 2 - minX * zoom;
  const y = pad + (availH - bh * zoom) / 2 - minY * zoom;
  return { x, y, panX: x, panY: y, zoom, scale: zoom };
}

function paramNumber(node: NodeInstance, pinId: string): number | null {
  const v = node.params[pinId];
  if (!v) return null;
  if (v.kind === "Float" || v.kind === "Int") return v.value;
  return null;
}

function pinDefaultNumber(spec: NodeSpec | undefined, pinId: string): number | null {
  const pin = spec?.inputs.find((p) => p.id === pinId);
  const v = pin?.default_value;
  if (!v) return null;
  if (v.kind === "Float" || v.kind === "Int") return v.value;
  return null;
}

function numberValue(
  node: NodeInstance,
  spec: NodeSpec | undefined,
  pin: PinDef,
  fallback = 0,
): number {
  return paramNumber(node, pin.id) ?? pinDefaultNumber(spec, pin.id) ?? fallback;
}

/* Connectivity lookups are O(1) against the memoized pin index
   (buildConnectedPinIndex) — never rescan graph.wires per pin. */
function pinConnected(
  byNodeId: ReadonlyMap<string, ReadonlySet<string>> | undefined,
  nodeId: string,
  pinId: string,
): boolean {
  return byNodeId?.get(nodeId)?.has(pinId) ?? false;
}

const SLIDER_BODY_H = 70;
/* Must mirror .bp-vec-axis height in blueprint.css. */
const AXIS_ROW_H = 22;

function hasSliderBody(node: NodeInstance): boolean {
  return node.kind === "input.float_slider" || node.kind === "input.int_slider";
}

function inputRowHeight(node: NodeInstance, pin: PinDef, connected: boolean): number {
  if (connected) return ROW_LINE_H;
  switch (pin.pin_type) {
    case "Float":
    case "Int":
      /* pin row + field/drag-bar row */
      return ROW_LINE_H + 32;
    case "String":
      return 50;
    /* X / Y / Z: pin row + control margin/padding + three compact axis rows. */
    case "Vec3":
      return ROW_LINE_H + 2 + 3 + 3 * AXIS_ROW_H + 2 * 3 + 1;
    case "Bool":
      return 46;
    default:
      return ROW_LINE_H;
  }
}

function hasInlineControl(node: NodeInstance, pin: PinDef, connected: boolean): boolean {
  if (connected) return false;
  return ["Float", "Int", "Bool", "String", "Vec3"].includes(pin.pin_type);
}

function nodeHeight(
  spec: NodeSpec | undefined,
  node: NodeInstance,
  connectedInputsByNodeId?: ReadonlyMap<string, ReadonlySet<string>>,
): number {
  /* Q-23B: subtitle + parameter-capsule strip sits between header and body. */
  if (!spec) return HEADER_H + READABILITY_STRIP_H + BODY_PAD_TOP + 44 + BODY_PAD_TOP;
  const inputSum = spec.inputs.reduce(
    (s, p) => s + inputRowHeight(node, p, pinConnected(connectedInputsByNodeId, node.id, p.id)),
    0,
  );
  const sliderExtra = hasSliderBody(node) ? SLIDER_BODY_H : 0;
  const outputSum = spec.outputs.length * ROW_LINE_H;
  return HEADER_H + READABILITY_STRIP_H + BODY_PAD_TOP + Math.max(inputSum + sliderExtra, outputSum, 26) + BODY_PAD_TOP;
}

function inputAnchor(
  spec: NodeSpec | undefined,
  node: NodeInstance,
  pinId: string,
  connectedInputsByNodeId?: ReadonlyMap<string, ReadonlySet<string>>,
): { x: number; y: number } {
  let y = node.position[1] + HEADER_H + READABILITY_STRIP_H + BODY_PAD_TOP + 11;
  if (spec) {
    for (const p of spec.inputs) {
      if (p.id === pinId) break;
      y += inputRowHeight(node, p, pinConnected(connectedInputsByNodeId, node.id, p.id));
    }
  }
  return { x: node.position[0] + 11, y };
}

function outputAnchor(
  spec: NodeSpec | undefined,
  node: NodeInstance,
  pinId: string,
): { x: number; y: number } {
  const idx = spec ? spec.outputs.findIndex((p) => p.id === pinId) : 0;
  return {
    x: node.position[0] + NODE_WIDTH - 11,
    y: node.position[1] + HEADER_H + READABILITY_STRIP_H + BODY_PAD_TOP + Math.max(0, idx) * ROW_LINE_H + 11,
  };
}

/* ------------------------------------------------------------------ */
/* Per-graph pin anchor cache (wheel-render perf)                      */
/*                                                                     */
/* inputAnchor/outputAnchor walk a node's pins; called per wire per    */
/* render that made large graphs O(wires x pins). The cache precomputes */
/* every node's input/output anchors in one O(nodes x pins) pass per    */
/* graph/spec change and wire rendering becomes an O(1) map lookup.     */
/* Pan/zoom do not change nodes, specs or connectivity, so the memo     */
/* survives wheel commits untouched. Pin ids missing from a node's      */
/* spec are absent from the cache — callers fall back to the direct     */
/* inputAnchor/outputAnchor formulas above (identical geometry).        */
/* ------------------------------------------------------------------ */

export interface PinAnchorCache {
  inputs: Map<string, { x: number; y: number }>;
  outputs: Map<string, { x: number; y: number }>;
}

export function anchorCacheKey(nodeId: string, pinId: string): string {
  return JSON.stringify([nodeId,pinId]);
}

export function buildPinAnchorCache(
  nodes: readonly NodeInstance[],
  specByKind: ReadonlyMap<string, NodeSpec>,
  connectedInputsByNodeId?: ReadonlyMap<string, ReadonlySet<string>>,
): PinAnchorCache {
  const inputs = new Map<string, { x: number; y: number }>();
  const outputs = new Map<string, { x: number; y: number }>();
  for (const node of nodes) {
    const spec = specByKind.get(node.kind);
    if (!spec) continue;
    let y = node.position[1] + HEADER_H + READABILITY_STRIP_H + BODY_PAD_TOP + 11;
    for (const p of spec.inputs) {
      inputs.set(anchorCacheKey(node.id, p.id), { x: node.position[0] + 11, y });
      y += inputRowHeight(node, p, pinConnected(connectedInputsByNodeId, node.id, p.id));
    }
    spec.outputs.forEach((p, idx) => {
      outputs.set(anchorCacheKey(node.id, p.id), {
        x: node.position[0] + NODE_WIDTH - 11,
        y:
          node.position[1] +
          HEADER_H +
          READABILITY_STRIP_H +
          BODY_PAD_TOP +
          idx * ROW_LINE_H +
          11,
      });
    });
  }
  return { inputs, outputs };
}

function bezierPath(x1: number, y1: number, x2: number, y2: number): string {
  const dx = Math.max(48, Math.abs(x2 - x1) * 0.45);
  return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
}

/* Grid background shared by the React style and the direct-DOM viewport
   writes during wheel/pan bursts (identical values either way). */
const GRID_BACKGROUND_IMAGE = [
  "radial-gradient(circle, rgba(255,255,255,0.07) 1px, transparent 1.4px)",
  "linear-gradient(to right, rgba(255,255,255,0.045) 1px, transparent 1px)",
  "linear-gradient(to bottom, rgba(255,255,255,0.045) 1px, transparent 1px)",
  "linear-gradient(to right, rgba(255,255,255,0.10) 1px, transparent 1px)",
  "linear-gradient(to bottom, rgba(255,255,255,0.10) 1px, transparent 1px)",
].join(",");

function gridBackground(pan: { x: number; y: number }, zoom: number): React.CSSProperties {
  const minor = 24 * zoom;
  return {
    backgroundImage: GRID_BACKGROUND_IMAGE,
    backgroundSize: `${minor}px ${minor}px, ${minor}px ${minor}px, ${minor}px ${minor}px, ${minor * 5}px ${minor * 5}px, ${minor * 5}px ${minor * 5}px`,
    backgroundPosition: `${pan.x}px ${pan.y}px`,
  };
}

/* Screen-px margin kept rendered beyond the viewport edges so nodes and
   wires scrolling into view during a wheel/pan burst are already in the
   DOM (and hit-testable) when they arrive. */
const VIEWPORT_OVERSCAN_PX = 360;

function pinsCompatible(a: PinType, b: PinType): boolean {
  if (a === "Exec" || b === "Exec") return a === b;
  if (a === b) return true;
  const numeric: PinType[] = ["Float", "Int"];
  if (numeric.includes(a) && numeric.includes(b)) return true;
  const baseOf = (t: PinType): PinType | null =>
    t === "FloatList" ? "Float" : t === "CurveList" ? "Curve" : t === "GeometryList" ? "Geometry" : null;
  if (baseOf(a) === b || baseOf(b) === a) return true;
  return false;
}

/**
 * One wire endpoint for compatibility checks: declared pin type plus the
 * owning node's pin id / kind (needed for the curve-preserving transform exception
 * below; omitted kinds simply never qualify for it).
 */
export interface WirePinEndpoint {
  pinType: PinType;
  pinId: string;
  nodeKind?: string | null;
}

/** Only transforms that preserve a single Curve on both runtimes can
 * bridge Curve and Geometry. Lists and mesh-only operations stay strict. */
export function pinsCompatibleForWire(a: WirePinEndpoint, b: WirePinEndpoint): boolean {
  if (pinsCompatible(a.pinType, b.pinType)) return true;
  const curveGeometryPair =
    (a.pinType === "Curve" && b.pinType === "Geometry") ||
    (a.pinType === "Geometry" && b.pinType === "Curve");
  if (!curveGeometryPair) return false;
  const geometryEndpoint = a.pinType === "Geometry" ? a : b;
  return (
    geometryEndpoint.pinId === "geometry" &&
    (geometryEndpoint.nodeKind === "transform.move" ||
      geometryEndpoint.nodeKind === "transform.rotate_axis" ||
      geometryEndpoint.nodeKind === "transform.rotate_z" ||
      geometryEndpoint.nodeKind === "transform.scale")
  );
}

function isEditableTarget(e: { target: EventTarget | null }): boolean {
  const t = e.target as HTMLElement | null;
  if (!t) return false;
  const tag = t.tagName;
  return tag === "INPUT" || tag === "TEXTAREA" || tag === "SELECT" || t.isContentEditable;
}

/**
 * Clamp the Add Node popup inside the canvas. The canvas has
 * `overflow: hidden`, so a popup opened near the right/bottom edge
 * (common in Split mode, where the blueprint pane is narrow/short)
 * would otherwise be clipped. Popup width mirrors `.bp-menu`
 * (342px); height estimates search + chips + the capped list.
 */
// Native wheel events round pointer coordinates to CSS pixels.
function atMenuOrigin(origin: { x: number; y: number }, e: { clientX: number; clientY: number }) {
  return Math.abs(origin.x - e.clientX) <= 1 && Math.abs(origin.y - e.clientY) <= 1;
}

const MENU_MAX_HEIGHT = 430;

function clampMenuPosition(
  x: number,
  y: number,
  containerW: number,
  containerH: number,
  menuH = MENU_MAX_HEIGHT,
): { x: number; y: number } {
  const margin = 12;
  const menuW = 342;
  const maxX = Math.max(margin, containerW - menuW - margin);
  const maxY = Math.max(margin, containerH - menuH - margin);
  return {
    x: Math.min(Math.max(margin, x), maxX),
    y: Math.min(Math.max(margin, y), maxY),
  };
}

/* ------------------------------------------------------------------ */
/* Numeric editing + Grasshopper-style scrubbers                       */
/* ------------------------------------------------------------------ */

function formatNumber(v: number, isInt: boolean): string {
  if (!Number.isFinite(v)) return "0";
  if (isInt) return String(Math.round(v));
  return String(Math.round(v * 1e6) / 1e6);
}

/** Returns null for partial drafts such as "", "-", "." or "1e". */
function parseNumericDraft(raw: string): number | null {
  const s = raw.trim();
  if (!s || s === "-" || s === "+" || s === "." || s === "-." || s === "+.") return null;
  const n = Number(s);
  return Number.isFinite(n) ? n : null;
}

/** Nominal scrub/range window around the current value. */
function scrubRange(value: number, isInt: boolean, fallback: number): { min: number; max: number } {
  const lo = Math.min(0, value, fallback);
  const hiBase = Math.max(1, Math.abs(value), Math.abs(fallback));
  const max = isInt ? Math.max(Math.ceil(hiBase * 2), 8) : Math.max(hiBase * 2, 1);
  return { min: lo, max };
}

/** Symmetric window for a coordinate axis, so ± is reachable from one bar. */
function axisScrubRange(value: number): { min: number; max: number } {
  const half = Math.max(1, Math.abs(value) * 2, Math.ceil(Math.abs(value)) + 1);
  return { min: -half, max: half };
}

interface NumericDraftInputProps {
  lengthNotice?: (cancelled: boolean) => void;
  value: number;
  isInt?: boolean;
  ariaLabel?: string;
  title?: string;
  className?: string;
  onCommit: (value: number) => void;
}

/**
 * Grasshopper-style numeric field.
 *
 * Holds its own string draft while editing, so typing `-`, `5.`, clearing
 * every digit or holding Backspace never snaps the value to `0` mid-edit (a
 * `type="number"` DOM would sanitise `-` away before any handler could see
 * it). Ordinary numbers commit live; lengths wait for the full unit suffix;
 * Enter and blur finalise, Escape discards. Pointer/mouse/key events never
 * bubble, so canvas pan, node delete and global shortcuts cannot hijack
 * typing.
 */
function NumericDraftInput({
  lengthNotice,
  value,
  isInt = false,
  ariaLabel,
  title,
  className = "bp-num-input",
  onCommit,
}: NumericDraftInputProps) {
  const [draft, setDraft] = useState<string | null>(null);
  /* Latest committed value, so blur/Enter handlers never act on a stale
     closure value after a live typing commit re-rendered the node. */
  const valueRef = useRef(value);
  valueRef.current = value;
  /* Set by Escape so the blur that follows does not re-commit the draft the
     user just rejected. */
  const discardRef = useRef(false);
  /* Value on focus: live typing already committed, so Escape has to put this
     back rather than merely drop the draft string. */
  const focusValueRef = useRef(value);

  const normalize = (raw: string): number | null => {
    const parsed = parseNumericDraft(raw);
    if (parsed === null) return null;
    return isInt ? Math.round(parsed) : parsed;
  };

  const commitDraft = (raw: string) => {
    const next = normalize(raw);
    if (next !== null && next !== valueRef.current) onCommit(next);
    return next;
  };

  const step = (delta: number) => {
    const base = valueRef.current;
    const next = isInt ? Math.round(base + delta) : Math.round((base + delta) * 1e6) / 1e6;
    setDraft(null);
    if (next !== base) onCommit(next);
  };

  return (
    <input
      type="text"
      inputMode={lengthNotice ? "text" : "decimal"}
      autoComplete="off"
      spellCheck={false}
      value={draft ?? formatNumber(value, isInt)}
      className={className}
      aria-label={ariaLabel}
      title={title}
      onFocus={(e) => {
        focusValueRef.current = valueRef.current;
        e.currentTarget.select();
      }}
      onChange={(e) => {
        const raw = e.currentTarget.value;
        setDraft(raw);
        if (!lengthNotice) commitDraft(raw);
      }}
      onKeyDown={(e) => {
        // Never let Delete/Backspace/Enter/arrows reach the canvas shortcuts.
        e.stopPropagation();
        if (lengthNotice && (e.key === "Enter" || e.key === "Escape")) {
          // Blur is the only write path, including Enter. Never publish a
          // numeric prefix while a suffix (450mm) is still being typed.
          e.preventDefault();
          discardRef.current = e.key === "Escape";
          e.currentTarget.blur();
          return;
        }
        if (e.key === "Enter") {
          const el = e.currentTarget;
          const next = commitDraft(el.value);
          setDraft(null);
          el.value = formatNumber(next ?? valueRef.current, isInt);
          e.preventDefault();
          el.blur();
        } else if (e.key === "Escape") {
          /* Cancel the whole edit: live typing already wrote each keystroke,
             so restore the value the field had on focus. */
          discardRef.current = true;
          setDraft(null);
          e.preventDefault();
          const restore = focusValueRef.current;
          if (restore !== valueRef.current) onCommit(restore);
          e.currentTarget.blur();
        } else if (e.key === "ArrowUp" || e.key === "ArrowDown") {
          e.preventDefault();
          const unit = e.shiftKey ? 10 : e.altKey ? 0.1 : 1;
          const delta = isInt ? Math.max(1, Math.round(unit)) : unit;
          const change = e.key === "ArrowUp" ? delta : -delta;
          if (lengthNotice) {
            const base = parseLengthDraft(e.currentTarget.value);
            if (base !== null) setDraft(formatNumber(base + change, false));
          } else step(change);
        }
      }}
      onBlur={(e) => {
        if (lengthNotice) {
          const cancelled = discardRef.current;
          discardRef.current = false;
          setDraft(null);
          if (draft === null) return;
          const next = parseLengthDraft(e.currentTarget.value);
          if (cancelled || next === null) lengthNotice(cancelled);
          else if (next !== valueRef.current) onCommit(next);
          return;
        }
        if (discardRef.current) {
          discardRef.current = false;
          setDraft(null);
          e.currentTarget.value = formatNumber(valueRef.current, isInt);
          return;
        }
        const el = e.currentTarget;
        const next = commitDraft(el.value);
        setDraft(null);
        el.value = formatNumber(next ?? valueRef.current, isInt);
      }}
      onPointerDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
    />
  );
}

/** Compact inline drag-bar shown next to every unconnected Float/Int field. */
function DragBar({
  value,
  isInt = false,
  min,
  max,
  bounded = false,
  ariaLabel,
  onChange,
  onScrubEnd,
  onReset,
}: {
  value: number;
  isInt?: boolean;
  min: number;
  max: number;
  /** True for real range sliders; false lets an inline field scrub past min/max. */
  bounded?: boolean;
  ariaLabel?: string;
  onChange: (v: number) => void;
  onScrubEnd?: () => void;
  onReset?: () => void;
}) {
  const dragRef = useRef<{ x: number; v: number; step: number; lo: number; hi: number } | null>(
    null,
  );
  const finishDrag = () => {
    if (!dragRef.current) return;
    dragRef.current = null;
    document.body.classList.remove("bp-scrubbing");
    onScrubEnd?.();
  };
  const boundedRef = useRef(bounded);
  boundedRef.current = bounded;
  /* Follow the live window, but hold it still for the duration of a drag so
     a window that the parent derives from the value cannot rescale the
     mapping under the cursor mid-gesture. */
  const rangeRef = useRef<{ min: number; max: number }>({ min, max });
  if (!dragRef.current) rangeRef.current = { min, max };
  const lo = rangeRef.current.min;
  const hi = rangeRef.current.max;
  const span = Math.max(1e-6, hi - lo);
  const t = Math.min(1, Math.max(0, (value - lo) / span));
  const stepBase = isInt ? Math.max(1, Math.round(span / 120)) : span / 160;

  const resolve = (v: number, l: number, h: number) => {
    /* Unbounded fields keep a sanity cap far outside the visible window, so
       the bar can scrub past its own ends (Grasshopper behaviour) without
       ever sending a non-finite value into the evaluator. */
    const limit = Math.max(Math.abs(l), Math.abs(h)) * 1e4;
    const clamped = boundedRef.current
      ? Math.min(h, Math.max(l, v))
      : Math.min(limit, Math.max(-limit, v));
    return isInt ? Math.round(clamped) : Math.round(clamped * 1000) / 1000;
  };

  useEffect(() => () => document.body.classList.remove("bp-scrubbing"), []);

  return (
    <div
      className="bp-dragbar"
      role="slider"
      tabIndex={0}
      aria-label={ariaLabel}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      title="Drag to scrub · Shift = fine · Alt = coarse · Double-click resets"
      onPointerDown={(e) => {
        e.stopPropagation();
        e.preventDefault();
        /* preventDefault blocks the implicit focus, so claim it ourselves:
           a focused slider keeps Delete / Backspace / letter keys from
           reaching the canvas shortcuts while the user is scrubbing. */
        e.currentTarget.focus();
        e.currentTarget.setPointerCapture(e.pointerId);
        /* Freeze the window for the whole gesture: the parent may hand us a
           new min/max as the value changes, which would rescale the mapping
           mid-drag and make the scrub accelerate. */
        dragRef.current = { x: e.clientX, v: value, step: stepBase, lo, hi };
        document.body.classList.add("bp-scrubbing");
      }}
      onPointerMove={(e) => {
        const d = dragRef.current;
        if (!d) return;
        const scale = e.shiftKey ? 0.1 : e.altKey ? 10 : 1;
        onChange(resolve(d.v + (e.clientX - d.x) * d.step * scale, d.lo, d.hi));
      }}
      onPointerUp={(e) => {
        finishDrag();
        try {
          e.currentTarget.releasePointerCapture(e.pointerId);
        } catch {
          /* pointer already released */
        }
      }}
      onPointerCancel={finishDrag}
      onLostPointerCapture={finishDrag}
      onDoubleClick={(e) => {
        e.stopPropagation();
        onReset?.();
      }}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
          e.preventDefault();
          onChange(resolve(value - stepBase, lo, hi));
          onScrubEnd?.();
        } else if (e.key === "ArrowRight" || e.key === "ArrowUp") {
          e.preventDefault();
          onChange(resolve(value + stepBase, lo, hi));
          onScrubEnd?.();
        }
      }}
    >
      <span className="bp-dragbar__fill" style={{ width: `${t * 100}%` }} />
      <span className="bp-dragbar__thumb" style={{ left: `${t * 100}%` }} />
    </div>
  );
}

/** Coloured X / Y / Z label that scrubs its coordinate on horizontal drag. */
function AxisScrubLabel({
  axis,
  value,
  onChange,
}: {
  axis: "x" | "y" | "z";
  value: number;
  onChange: (v: number) => void;
}) {
  const dragRef = useRef<{ x: number; v: number } | null>(null);
  useEffect(() => () => document.body.classList.remove("bp-scrubbing"), []);
  return (
    <span
      className={`bp-vec-axis__label is-${axis}`}
      title={`${axis.toUpperCase()} — drag to scrub · Shift ×0.1 · Alt ×10`}
      onPointerDown={(e) => {
        e.stopPropagation();
        e.preventDefault();
        e.currentTarget.setPointerCapture(e.pointerId);
        dragRef.current = { x: e.clientX, v: value };
        document.body.classList.add("bp-scrubbing");
      }}
      onPointerMove={(e) => {
        const d = dragRef.current;
        if (!d) return;
        const step = e.shiftKey ? 0.01 : e.altKey ? 1 : 0.1;
        onChange(Math.round((d.v + (e.clientX - d.x) * step) * 1e4) / 1e4);
      }}
      onPointerUp={(e) => {
        dragRef.current = null;
        document.body.classList.remove("bp-scrubbing");
        try {
          e.currentTarget.releasePointerCapture(e.pointerId);
        } catch {
          /* pointer already released */
        }
      }}
      onPointerCancel={() => {
        dragRef.current = null;
        document.body.classList.remove("bp-scrubbing");
      }}
      onDoubleClick={(e) => e.stopPropagation()}
    >
      {axis.toUpperCase()}
    </span>
  );
}

/* ------------------------------------------------------------------ */
/* Props + drag state types                                            */
/* ------------------------------------------------------------------ */

export interface BlueprintCanvasProps {
  graph: BlueprintGraph;
  catalog: NodeSpec[];
  presets?: BlueprintGraph[];
  result?: EvaluationResult | null;
  selectedNodeId?: string | null;
  onSelectedNodeChange?: (id: string | null) => void;
  /* P-3.5B: bake the current Blueprint preview into editable 3D geometry. */
  onFillCurveSlot?: (slot: NodeInstance) => void;
  onBakeToScene?: (target: {kind:"node"; nodeId:string} | {kind:"all"}) => void;
  onGraphChange: (graph: BlueprintGraph, mode?: "scrub") => void;
  onScrubEnd?: () => void;
  onCompile: () => void | Promise<void>;
  compiling?: boolean;
  autoEval: boolean;
  onAutoEvalChange: (v: boolean) => void;
  onPresetSelect?: (preset: BlueprintGraph) => void;
  language?: "en" | "zh-CN";
  /* Q-23B: externally-owned comment groups (e.g. restored from a project
     file or a Grasshopper import). When provided, this prop is the source
     of truth and every internal change is reported back through
     onCommentGroupsChange; when omitted, groups stay local UI state. */
  commentGroups?: BlueprintCommentGroup[];
  onCommentGroupsChange?: (groups: BlueprintCommentGroup[]) => void;
  /** Session and graph both read synchronously across native project replacement. */
  graphHistoryOwner?: { readonly session: object; readonly graph: BlueprintGraph };
  /* Q-23B: a .gh/.ghx file was imported via the toolbar button or by
     dropping it on the canvas. When provided, the parent owns applying
     the result (graph + comment groups + immediate compile); otherwise
     the canvas applies it locally through onGraphChange/onCompile. */
  onImportGrasshopperFile?: (file: File) => Promise<boolean>;
}

type DragState =
  | { kind: "pan"; node?: NodeInstance; startX: number; startY: number; panX: number; panY: number; button: number; moved: boolean }
  | {
      kind: "node";
      id: string;
      startX: number;
      startY: number;
      orig: [number, number];
      members?: Array<{ id: string; orig: [number, number] }>;
    }
  | {
      kind: "wire";
      fromNode: string;
      fromPin: string;
      fromType: PinType;
      fromDirection: "Input" | "Output";
      x: number;
      y: number;
    };

interface MenuState {
  node?: NodeInstance;
  x: number;
  y: number;
  wx: number;
  wy: number;
}

/* ------------------------------------------------------------------ */
/* Component                                                           */
/* ------------------------------------------------------------------ */

export default function BlueprintCanvas(props: BlueprintCanvasProps) {
  const {
    graph,
    catalog,
    result = null,
    onGraphChange,
    onCompile,
    compiling = false,
    autoEval,
    onAutoEvalChange,
    language = "en",
  } = props;

  const containerRef = useRef<HTMLDivElement | null>(null);
  const worldRef = useRef<HTMLDivElement | null>(null);
  const [pan, setPan] = useState({ x: 42, y: 34 });
  const [zoom, setZoom] = useState(0.92);
  /* Container size for viewport culling; 0x0 (unknown) renders everything. */
  const [containerSize, setContainerSize] = useState({ width: 0, height: 0 });
  const [internalSelected, setInternalSelected] = useState<string | null>(null);
  /* Q-14B: Shift+click multi-selection + UE comment groups (local UI state). */
  const [selectedIds, setSelectedIds] = useState<string[]>([]);
  /* Q-23B: comment groups may be externally owned (props.commentGroups) —
     App restores them from project files and Grasshopper imports. The
     internal state is only the fallback for uncontrolled use; the wrapper
     setter below keeps both in sync and reports changes upward. */
  const [internalCommentGroups, setInternalCommentGroups] = useState<BlueprintCommentGroup[]>([]);
  const commentGroups = props.commentGroups ?? internalCommentGroups;
  const commentGroupsRef = useRef(commentGroups);
  commentGroupsRef.current = commentGroups;
  const setCommentGroups = useCallback(
    (
      updater:
        | BlueprintCommentGroup[]
        | ((prev: BlueprintCommentGroup[]) => BlueprintCommentGroup[]),
    ) => {
      const next =
        typeof updater === "function" ? updater(commentGroupsRef.current) : updater;
      commentGroupsRef.current = next;
      setInternalCommentGroups(next);
      props.onCommentGroupsChange?.(next);
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [props.onCommentGroupsChange],
  );
  const [showMinimap, setShowMinimap] = useState(false);
  const [arrangeOpen, setArrangeOpen] = useState(false);
  const [minimapDragging, setMinimapDragging] = useState(false);
  const [ghImportNote, setGhImportNote] = useState<string | null>(null);
  const [ghDragOver, setGhDragOver] = useState(false);
  const ghFileInputRef = useRef<HTMLInputElement | null>(null);
  const [wireDrag, setWireDrag] = useState<Extract<DragState, { kind: "wire" }> | null>(null);
  const [hoverPin, setHoverPin] = useState<{ node: string; pin: string } | null>(null);
  const [hoverWire, setHoverWire] = useState<string | null>(null);
  const [menu, setMenu] = useState<MenuState | null>(null);
  // At the right/bottom edges a clamped context menu can open UNDER the
  // pointer. Until the user engages the menu, keep the first wheel at
  // the opening point on the canvas instead of scrolling a random item.
  const menuOrigin = useRef<{ x: number; y: number } | null>(null);
  const [menuSearch, setMenuSearch] = useState("");
  const [menuCategory, setMenuCategory] = useState<NodeCategory | "All">("All");
  /* P-3.5B: Grasshopper component ribbon. */
  const [ribbonTab, setRibbonTab] = useState("Params");
  const [ribbonCollapsed, setRibbonCollapsed] = useState(false);

  const selectedNodeId =
    props.selectedNodeId !== undefined ? props.selectedNodeId : internalSelected;
  /* P-3.5B: mirror selection changes upward. Internal gestures already
     report synchronously below; this effect covers externally-driven
     selectedNodeId prop changes (and keeps the two paths deduplicated). */
  const lastReportedSelectionRef = useRef<string | null>(selectedNodeId);
  useEffect(() => {
    if (lastReportedSelectionRef.current === selectedNodeId) return;
    lastReportedSelectionRef.current = selectedNodeId;
    props.onSelectedNodeChange?.(selectedNodeId);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedNodeId, props.onSelectedNodeChange]);
  const setSelected = useCallback(
    (id: string | null) => {
      setInternalSelected(id);
      setSelectedIds(id ? [id] : []);
      lastReportedSelectionRef.current = id;
      props.onSelectedNodeChange?.(id);
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [props.onSelectedNodeChange],
  );

  const selectedIdsRef = useRef(selectedIds);
  selectedIdsRef.current = selectedIds;

  const effectiveSelectedIds = useCallback((): string[] => {
    if (selectedIdsRef.current.length > 0) return [...selectedIdsRef.current];
    const single = selectedNodeIdRef.current;
    return single ? [single] : [];
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  /** Shift+click toggle; returns the new multi-selection. */
  const toggleSelection = useCallback(
    (nodeId: string): string[] => {
      const cur = effectiveSelectedIds();
      const next = cur.includes(nodeId) ? cur.filter((id) => id !== nodeId) : [...cur, nodeId];
      setSelectedIds(next);
      setInternalSelected(nodeId);
      lastReportedSelectionRef.current = nodeId;
      props.onSelectedNodeChange?.(next[next.length - 1] ?? null);
      return next;
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [effectiveSelectedIds, props.onSelectedNodeChange],
  );

  const dragRef = useRef<DragState | null>(null);
  const graphRef = useRef(graph);
  graphRef.current = graph;
  /* panRef/zoomRef are the source of truth for the viewport during a
     wheel/pan burst: events accumulate into them and into the DOM
     transform immediately, and React state (pan/zoom) catches up once
     per animation frame. They are therefore only written by the
     viewport helpers below — never derive them from committed state
     during render, or a render landing mid-burst would rewind the
     accumulated burst to the last committed frame. */
  const panRef = useRef(pan);
  const zoomRef = useRef(zoom);
  const wheelRafRef = useRef<number | null>(null);
  const onGraphChangeRef = useRef(onGraphChange);
  onGraphChangeRef.current = onGraphChange;
  const selectedNodeIdRef = useRef(selectedNodeId);
  selectedNodeIdRef.current = selectedNodeId;

  const applyViewportToDom = useCallback((nextPan: { x: number; y: number }, nextZoom: number) => {
    const world = worldRef.current;
    if (world) {
      world.style.transform = `translate(${nextPan.x}px, ${nextPan.y}px) scale(${nextZoom})`;
    }
    const el = containerRef.current;
    if (el) {
      const bg = gridBackground(nextPan, nextZoom);
      el.style.backgroundImage = bg.backgroundImage as string;
      el.style.backgroundSize = bg.backgroundSize as string;
      el.style.backgroundPosition = bg.backgroundPosition as string;
    }
  }, []);

  const cancelPendingViewportCommit = useCallback(() => {
    if (wheelRafRef.current !== null) {
      cancelAnimationFrame(wheelRafRef.current);
      wheelRafRef.current = null;
    }
  }, []);

  /** Commit the live ref viewport to React state (once per frame). */
  const scheduleViewportCommit = useCallback(() => {
    if (wheelRafRef.current !== null) return;
    if (typeof requestAnimationFrame !== "function") {
      setZoom(zoomRef.current);
      setPan(panRef.current);
      return;
    }
    wheelRafRef.current = requestAnimationFrame(() => {
      wheelRafRef.current = null;
      setZoom(zoomRef.current);
      setPan(panRef.current);
    });
  }, []);

  /** Live viewport update: refs + DOM now, React state this frame. */
  const setViewportLive = useCallback(
    (nextPan: { x: number; y: number }, nextZoom: number) => {
      panRef.current = nextPan;
      zoomRef.current = nextZoom;
      applyViewportToDom(nextPan, nextZoom);
      scheduleViewportCommit();
    },
    [applyViewportToDom, scheduleViewportCommit],
  );

  /** Immediate viewport update (fit, zoom buttons, discrete pans). */
  const commitViewport = useCallback(
    (nextPan: { x: number; y: number }, nextZoom: number) => {
      cancelPendingViewportCommit();
      panRef.current = nextPan;
      zoomRef.current = nextZoom;
      applyViewportToDom(nextPan, nextZoom);
      setZoom(nextZoom);
      setPan(nextPan);
    },
    [applyViewportToDom, cancelPendingViewportCommit],
  );

  /**
   * Flush a pending wheel/pan commit synchronously before any DOM hit
   * test (elementFromPoint): the culled node/wire set and pin positions
   * must reflect the live viewport, not the last committed frame.
   * No-op when nothing is pending.
   */
  const flushPendingViewport = useCallback(() => {
    if (wheelRafRef.current === null) return;
    cancelPendingViewportCommit();
    flushSync(() => {
      setZoom(zoomRef.current);
      setPan(panRef.current);
    });
  }, [cancelPendingViewportCommit]);

  /* Track the container size so viewport culling stays correct across
     resizes (unknown size renders the whole graph). */
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const update = () => {
      const rect = el.getBoundingClientRect();
      setContainerSize((prev) =>
        Math.abs(prev.width - rect.width) < 0.5 && Math.abs(prev.height - rect.height) < 0.5
          ? prev
          : { width: rect.width, height: rect.height },
      );
    };
    update();
    if (typeof ResizeObserver === "undefined") return;
    const ro = new ResizeObserver(update);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  /* Drop a pending viewport commit on unmount. */
  useEffect(() => cancelPendingViewportCommit, [cancelPendingViewportCommit]);

  /* Undo/redo history: snapshots of the graph before each change burst. */
  const graphHistoryOwner = props.graphHistoryOwner;
  const documentDomain = graphHistoryOwner?.session;
  const historyDomainRef = useRef(documentDomain);
  const [history, setHistory] = useState<BlueprintHistoryState>(() => createBlueprintHistory());
  const historyRef = useRef(history);
  historyRef.current = history;
  const applyingHistoryRef = useRef(false);
  const lastGraphRef = useRef(graph);
  const lastHistoryPushAtRef = useRef(0);
  const ownsHistory = useCallback(() =>
    graphHistoryOwner?.session === documentDomain && historyDomainRef.current === documentDomain &&
    (!graphHistoryOwner || graphHistoryOwner.graph === graphRef.current),
  [documentDomain, graphHistoryOwner]);

  useLayoutEffect(() => {
    if (historyDomainRef.current === documentDomain || graphHistoryOwner?.session !== documentDomain) return;
    historyDomainRef.current = documentDomain;
    // The store's new session may render before React publishes the new graph.
    lastGraphRef.current = graphHistoryOwner?.graph ?? graph;
    lastHistoryPushAtRef.current = Number.NEGATIVE_INFINITY;
    applyingHistoryRef.current = false;
    const empty = createBlueprintHistory();
    historyRef.current = empty;
    setHistory(empty);
    setSelected(null);
  }, [documentDomain, graph, graphHistoryOwner, setSelected]);

  const undoBlueprint = useCallback(() => {
    if (!ownsHistory()) return;
    const { history: nextHistory, graph: previous } = undoBlueprintSnapshot(
      historyRef.current,
      graphRef.current,
    );
    if (nextHistory === historyRef.current) return;
    applyingHistoryRef.current = true;
    lastGraphRef.current = previous;
    setHistory(nextHistory);
    onGraphChangeRef.current(cloneBlueprintGraph(previous));
    setSelected(null);
  }, [ownsHistory, setSelected]);

  const redoBlueprint = useCallback(() => {
    if (!ownsHistory()) return;
    const { history: nextHistory, graph: next } = redoBlueprintSnapshot(
      historyRef.current,
      graphRef.current,
    );
    if (nextHistory === historyRef.current) return;
    applyingHistoryRef.current = true;
    lastGraphRef.current = next;
    setHistory(nextHistory);
    onGraphChangeRef.current(cloneBlueprintGraph(next));
    setSelected(null);
  }, [ownsHistory, setSelected]);

  const duplicateNode = useCallback(
    (nodeId?: string | null) => {
      const id = nodeId ?? selectedNodeIdRef.current;
      if (!id) return;
      const result = duplicateBlueprintNode(graphRef.current, id);
      if (!result.nodeId || result.graph === graphRef.current) return;
      onGraphChangeRef.current(result.graph);
      setSelected(result.nodeId);
    },
    [setSelected],
  );

  /** Q-14B: wrap the effective selection in a UE comment-box frame. */
  const wrapSelectedInCommentGroup = useCallback((): BlueprintCommentGroup | null => {
    const g = graphRef.current;
    const ids = effectiveSelectedIds();
    if (ids.length === 0) return null;
    const heights = new Map<string, number>(
      g.nodes.map((n) => [
        n.id,
        nodeHeight(specByKindRef.current.get(n.kind), n, connectedInputsRef.current),
      ]),
    );
    const group = createCommentGroupFromNodes(g.nodes, ids, `Group ${commentGroups.length + 1}`, {
      heights,
    });
    if (!group) return null;
    setCommentGroups((prev) => [...prev, group]);
    return group;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [effectiveSelectedIds, commentGroups.length]);

  /** Q-14B: align/distribute the effective selection in place. */
  const applyAlign = useCallback(
    (mode: BlueprintAlignMode) => {
      const ids = effectiveSelectedIds();
      if (ids.length < 2) return;
      const g = graphRef.current;
      const nextNodes = alignNodesPositions(g.nodes, ids, mode);
      onGraphChangeRef.current({ ...g, nodes: nextNodes });
    },
    [effectiveSelectedIds],
  );

  /** Delete every node in the effective (multi-)selection. */
  const deleteSelectedNodes = useCallback(() => {
    const ids = new Set(effectiveSelectedIds());
    if (ids.size === 0) return;
    const g = graphRef.current;
    onGraphChangeRef.current({
      ...g,
      nodes: g.nodes.filter((n) => !ids.has(n.id)),
      wires: g.wires.filter((w) => !ids.has(w.from_node) && !ids.has(w.to_node)),
    });
    setSelected(null);
  }, [effectiveSelectedIds, setSelected]);

  const specByKind = useMemo(() => {
    const m = new Map<string, NodeSpec>();
    catalog.forEach((s) => m.set(s.kind, s));
    return m;
  }, [catalog]);

  const nodeById = useMemo(() => {
    const m = new Map<string, NodeInstance>();
    graph.nodes.forEach((n) => m.set(n.id, n));
    return m;
  }, [graph.nodes]);

  // Import warnings and evaluation results may describe a previous graph.
  // Resolve targets from the current document only, by ID rather than label.
  const unmapped = useMemo(() => graph.nodes.filter(n => isGhUnmappedKind(n.kind)), [graph.nodes]);
  const nextUnmapped = useMemo(() => {
    if (!unmapped.length) return undefined;
    const index = unmapped.findIndex(n => n.id === selectedNodeId);
    return unmapped[(index + 1) % unmapped.length];
  }, [unmapped, selectedNodeId]);

  /* One-pass connectivity index (inputs + outputs) shared by height,
     anchor, pin-connected and inline-control lookups. */
  const connectedPinIndex = useMemo(
    () => buildConnectedPinIndex(graph.wires),
    [graph.wires],
  );
  const connectedInputsByNodeId = connectedPinIndex.inputsByNodeId;
  const connectedOutputsByNodeId = connectedPinIndex.outputsByNodeId;

  const wireById = useMemo(() => {
    const m = new Map<string, Wire>();
    graph.wires.forEach((w) => m.set(w.id, w));
    return m;
  }, [graph.wires]);

  /* Per-kind pin lookup for wire type/title resolution (was a
     spec.inputs/outputs.find per wire per render). */
  const pinLookupByKind = useMemo(() => {
    const m = new Map<
      string,
      { inputs: Map<string, PinDef>; outputs: Map<string, PinDef> }
    >();
    for (const spec of catalog) {
      m.set(spec.kind, {
        inputs: new Map(spec.inputs.map((p) => [p.id, p] as const)),
        outputs: new Map(spec.outputs.map((p) => [p.id, p] as const)),
      });
    }
    return m;
  }, [catalog]);

  /* Cached node heights: one O(nodes x pins) pass per graph/spec/
     connectivity change, reused by culling, fit, minimap and layout
     instead of recomputing (with wire scans) on demand. */
  const nodeHeightById = useMemo(() => {
    const m = new Map<string, number>();
    for (const n of graph.nodes) {
      m.set(n.id, nodeHeight(specByKind.get(n.kind), n, connectedInputsByNodeId));
    }
    return m;
  }, [graph.nodes, specByKind, connectedInputsByNodeId]);

  /* Cached pin anchors for wire endpoints (see buildPinAnchorCache). */
  const pinAnchorCache = useMemo(
    () => buildPinAnchorCache(graph.nodes, specByKind, connectedInputsByNodeId),
    [graph.nodes, specByKind, connectedInputsByNodeId],
  );

  const specByKindRef = useRef(specByKind);
  specByKindRef.current = specByKind;
  const connectedInputsRef = useRef<ReadonlyMap<string, ReadonlySet<string>>>(
    connectedInputsByNodeId,
  );
  connectedInputsRef.current = connectedInputsByNodeId;

  /* P-3.5B: components shown by the active Grasshopper ribbon tab. */
  const ribbonSpecs = useMemo(() => {
    const tab = GH_RIBBON_TABS.find((tb) => tb.id === ribbonTab);
    if (!tab) return [];
    return catalog.filter((spec) => specMatchesRibbonTab(spec, tab));
  }, [catalog, ribbonTab]);

  const badges = useMemo(() => nodeDiagnostics(result?.diagnostics ?? []), [result?.diagnostics]);

  /* Q-23B: data-flow highlighting — selecting a node emphasizes its whole
     upstream/downstream neighbourhood and dims everything else. */
  const dataFlowHighlight = useMemo(
    () =>
      computeDataFlowHighlight(
        graph,
        selectedIds.length > 0 ? selectedIds : selectedNodeId ? [selectedNodeId] : [],
      ),
    [graph, selectedIds, selectedNodeId],
  );

  /* Q-23B: wire hover tooltip payload (source/target pin names + type). */
  const hoverWireInfo = useMemo(() => {
    if (!hoverWire) return null;
    const wire = wireById.get(hoverWire);
    return wire ? describeWire(wire, graph, specByKind, language) : null;
  }, [graph, hoverWire, specByKind, language, wireById]);

  /* Q-23B: interactive minimap geometry (bottom-right, toggleable). */
  const MINIMAP_W = 152;
  const MINIMAP_H = 96;
  const minimapHeightForNode = useCallback(
    (n: NodeInstance) =>
      nodeHeightById.get(n.id) ??
      nodeHeight(specByKind.get(n.kind), n, connectedInputsByNodeId),
    [nodeHeightById, specByKind, connectedInputsByNodeId],
  );
  const minimapTransform = useMemo(
    () =>
      computeMinimapTransform(graph.nodes, { width: MINIMAP_W, height: MINIMAP_H }, {
        nodeWidth: NODE_WIDTH,
        heightForNode: minimapHeightForNode,
        padding: 8,
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [graph.nodes, minimapHeightForNode],
  );
  const minimapViewport = useMemo(() => {
    const size = {
      width: containerSize.width > 0 ? containerSize.width : 800,
      height: containerSize.height > 0 ? containerSize.height : 600,
    };
    return getMinimapViewportRect(minimapTransform, pan, zoom, size);
  }, [minimapTransform, pan, zoom, containerSize]);

  /** Q-23B: click/drag on the minimap pans the main canvas to that point. */
  const panFromMinimapPointer = (clientX: number, clientY: number, el: HTMLElement) => {
    const rect = el.getBoundingClientRect();
    const containerRect = containerRef.current?.getBoundingClientRect();
    const size = {
      width: containerRect?.width ?? 800,
      height: containerRect?.height ?? 600,
    };
    const nextPan = panForMinimapPoint(
      { x: clientX - rect.left, y: clientY - rect.top },
      minimapTransform,
      size,
      zoomRef.current,
    );
    setViewportLive(nextPan, zoomRef.current);
  };

  const toWorld = useCallback((clientX: number, clientY: number) => {
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return { x: 0, y: 0 };
    return {
      x: (clientX - rect.left - panRef.current.x) / zoomRef.current,
      y: (clientY - rect.top - panRef.current.y) / zoomRef.current,
    };
  }, []);

  /* ---------------- fit whole graph in view ---------------- */
  const fitView = useCallback(() => {
    const container = containerRef.current;
    const g = graphRef.current;
    if (!container || g.nodes.length === 0) {
      commitViewport({ x: 42, y: 34 }, 0.92);
      return;
    }
    const rect = container.getBoundingClientRect();
    const cw = rect.width;
    const ch = rect.height;
    if (!Number.isFinite(cw) || !Number.isFinite(ch) || cw <= 0 || ch <= 0) return;
    const heights = new Map<string, number>(
      g.nodes.map((n) => [
        n.id,
        nodeHeight(specByKindRef.current.get(n.kind), n, connectedInputsRef.current),
      ]),
    );
    const fit = computeFitTransform(g.nodes, cw, ch, {
      padding: 20,
      minZoom: 0.10,
      maxZoom: 1.05,
      heights,
    });
    commitViewport({ x: fit.x, y: fit.y }, fit.zoom);
  }, [commitViewport]);

  // Auto-fit when a new graph loads (e.g. File -> Showcase). Keyed by
  // name + first node id so ordinary edits / drags / auto-layout do not
  // yank the viewport, while loading any showcase frames the whole graph.
  const graphFitKey = `${graph.name ?? ""}:${graph.nodes[0]?.id ?? ""}`;
  useEffect(() => {
    let raf = 0;
    let retries = 0;
    const run = () => {
      const rect = containerRef.current?.getBoundingClientRect();
      if ((!rect || rect.width < 10 || rect.height < 10) && retries < 2) {
        retries += 1;
        raf = requestAnimationFrame(run);
        return;
      }
      fitView();
    };
    raf = requestAnimationFrame(run);
    return () => cancelAnimationFrame(raf);
  }, [graphFitKey, fitView]);

  /* Snapshot the pre-change graph on every edit. Rapid bursts (node
     drags, slider scrubs, typing) coalesce into one step per 500ms so
     a single Undo returns to the state before the gesture, not to an
     intermediate keystroke. Undo/redo-applied graphs are skipped. */
  useEffect(() => {
    if (!ownsHistory() || (graphHistoryOwner && graphHistoryOwner.graph !== graph)) return;
    const previous = lastGraphRef.current;
    if (applyingHistoryRef.current) {
      applyingHistoryRef.current = false;
      lastGraphRef.current = graph;
      return;
    }
    lastGraphRef.current = graph;
    if (previous === graph) return;
    const now = Date.now();
    if (now - lastHistoryPushAtRef.current < 500) return;
    lastHistoryPushAtRef.current = now;
    setHistory((h) => pushBlueprintSnapshot(h, previous));
  }, [graph, graphHistoryOwner, ownsHistory]);

  const updateNodeParam = useCallback((nodeId: string, pinId: string, value: PinValue, mode?: "scrub") => {
    const g = graphRef.current;
    const next: BlueprintGraph = {
      ...g,
      nodes: g.nodes.map((n) =>
        n.id === nodeId ? { ...n, params: { ...n.params, [pinId]: value } } : n,
      ),
    };
    onGraphChangeRef.current(next, mode);
  }, []);

  const deleteNode = useCallback(
    (nodeId: string) => {
      const g = graphRef.current;
      onGraphChangeRef.current({
        ...g,
        nodes: g.nodes.filter((n) => n.id !== nodeId),
        wires: g.wires.filter((w) => w.from_node !== nodeId && w.to_node !== nodeId),
      });
      setSelected(null);
    },
    [setSelected],
  );

  /* P-3.5B: Grasshopper-style per-node preview eye (node.preview). */
  const toggleNodePreview = useCallback((nodeId: string) => {
    const g = graphRef.current;
    onGraphChangeRef.current({
      ...g,
      nodes: g.nodes.map((n) => {
        if (n.id !== nodeId) return n;
        const current = (n as PreviewableNode).preview;
        return { ...n, preview: current === false } as NodeInstance;
      }),
    });
  }, []);

  const createWire = useCallback(
    (
      fromNode: string,
      fromPin: string,
      fromType: PinType,
      toNode: string,
      toPin: string,
      toType: PinType,
    ) => {
      if (fromNode === toNode && fromPin === toPin) return;
      const g = graphRef.current;
      if (
        !pinsCompatibleForWire(
          {
            pinType: fromType,
            pinId: fromPin,
            nodeKind: g.nodes.find((n) => n.id === fromNode)?.kind,
          },
          {
            pinType: toType,
            pinId: toPin,
            nodeKind: g.nodes.find((n) => n.id === toNode)?.kind,
          },
        )
      ) {
        return;
      }
      const next = connectSingleInput(g, {
        id: uid("wire"),
        from_node: fromNode,
        from_pin: fromPin,
        to_node: toNode,
        to_pin: toPin,
      });
      if (next !== g) onGraphChangeRef.current(next);
    },
    [],
  );

  /* ---------------- window pointer handling ---------------- */
  useEffect(() => {
    const pinFromPoint = (x: number, y: number) => {
      /* A wheel/pan burst may have moved the DOM transform without yet
         committing React state (culled set); flush it first so this hit
         test never runs against stale pin positions. */
      flushPendingViewport();
      const el = document.elementFromPoint(x, y)?.closest("[data-bp-pin]") as HTMLElement | null;
      if (!el) return null;
      return {
        nodeId: el.dataset.nodeId ?? "",
        pinId: el.dataset.pinId ?? "",
        pinType: (el.dataset.pinType ?? "Float") as PinType,
        direction: (el.dataset.pinDir ?? "Input") as "Input" | "Output",
      };
    };

    const onMove = (e: PointerEvent) => {
      const drag = dragRef.current;
      if (!drag) return;
      if (drag.kind === "pan") {
        const dx = e.clientX - drag.startX;
        const dy = e.clientY - drag.startY;
        if (Math.hypot(dx, dy) > 3) drag.moved = true;
        setViewportLive({ x: drag.panX + dx, y: drag.panY + dy }, zoomRef.current);
      } else if (drag.kind === "node") {
        const dx = (e.clientX - drag.startX) / zoomRef.current;
        const dy = (e.clientY - drag.startY) / zoomRef.current;
        const g = graphRef.current;
        const members = drag.members && drag.members.length > 0
          ? drag.members
          : [{ id: drag.id, orig: drag.orig }];
        const origById = new Map(members.map((mm) => [mm.id, mm.orig]));
        onGraphChangeRef.current({
          ...g,
          nodes: g.nodes.map((n) => {
            const orig = origById.get(n.id);
            return orig
              ? { ...n, position: [orig[0] + dx, orig[1] + dy] as [number, number] }
              : n;
          }),
        });
      } else if (drag.kind === "wire") {
        const rect = containerRef.current?.getBoundingClientRect();
        if (!rect) return;
        const wx = (e.clientX - rect.left - panRef.current.x) / zoomRef.current;
        const wy = (e.clientY - rect.top - panRef.current.y) / zoomRef.current;
        const next = { ...drag, x: wx, y: wy };
        dragRef.current = next;
        setWireDrag(next);
        const hit = pinFromPoint(e.clientX, e.clientY);
        const dragNodeKind = hit
          ? graphRef.current.nodes.find((n) => n.id === drag.fromNode)?.kind
          : undefined;
        const hitNodeKind = hit
          ? graphRef.current.nodes.find((n) => n.id === hit.nodeId)?.kind
          : undefined;
        const compat =
          hit &&
          hit.direction !== drag.fromDirection &&
          !(hit.nodeId === drag.fromNode && hit.pinId === drag.fromPin) &&
          pinsCompatibleForWire(
            { pinType: drag.fromType, pinId: drag.fromPin, nodeKind: dragNodeKind },
            { pinType: hit.pinType, pinId: hit.pinId, nodeKind: hitNodeKind },
          );
        const hov = compat ? { node: hit.nodeId, pin: hit.pinId } : null;
        setHoverPin((prev) =>
          prev?.node === hov?.node && prev?.pin === hov?.pin ? prev : hov,
        );
      }
    };

    const onUp = (e: PointerEvent) => {
      const drag = dragRef.current;
      dragRef.current = null;
      // Right-click (without drag) opens the context menu; right-drag pans.
      if (drag && drag.kind === "pan" && drag.button === 2 && !drag.moved) {
        const rect = containerRef.current?.getBoundingClientRect();
        if (rect) {
          const wx = (e.clientX - rect.left - panRef.current.x) / zoomRef.current;
          const wy = (e.clientY - rect.top - panRef.current.y) / zoomRef.current;
          const pos = clampMenuPosition(
            e.clientX - rect.left,
            e.clientY - rect.top,
            rect.width,
            rect.height,
            drag.node ? 132 : MENU_MAX_HEIGHT,
          );
          menuOrigin.current = { x: e.clientX, y: e.clientY };
          setMenu({ x: pos.x, y: pos.y, wx, wy, node: drag.node });
          setMenuSearch("");
          setMenuCategory("All");
        }
        return;
      }
      if (!drag || drag.kind !== "wire") return;
      const hit = pinFromPoint(e.clientX, e.clientY);
      setWireDrag(null);
      setHoverPin(null);
      if (!hit) return;
      if (hit.direction === drag.fromDirection) return;
      if (hit.nodeId === drag.fromNode && hit.pinId === drag.fromPin) return;
      if (drag.fromDirection === "Output") {
        createWire(drag.fromNode, drag.fromPin, drag.fromType, hit.nodeId, hit.pinId, hit.pinType);
      } else {
        createWire(hit.nodeId, hit.pinId, hit.pinType, drag.fromNode, drag.fromPin, drag.fromType);
      }
    };

    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    return () => {
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
    };
  }, [createWire, flushPendingViewport, setViewportLive]);

  /* ---------------- wheel zoom (around cursor) ---------------- */
  /* Wheel events (notably trackpads) arrive far more often than the
     screen refreshes. Each event used to setZoom+setPan, re-rendering
     the whole canvas per event. Now events only accumulate into the
     viewport refs and paint the transform/grid directly; React state
     commits at most once per animation frame (see setViewportLive),
     and pointer hit tests flush that commit first (pinFromPoint). */
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      const origin = menuOrigin.current;
      if (origin && atMenuOrigin(origin, e)) {
        menuOrigin.current = null;
        setMenu(null);
      } else if (e.target instanceof Element && e.target.closest(".bp-menu")) return;
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const next = computeWheelZoom(
        panRef.current,
        zoomRef.current,
        { x: e.clientX - rect.left, y: e.clientY - rect.top },
        e.deltaY,
      );
      // Zoom is the only degree of freedom. At either clamp, a fresh pan
      // object (even with identical coordinates) would repaint the graph.
      if (next.zoom === zoomRef.current) return;
      setViewportLive(next.pan, next.zoom);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [setViewportLive]);

  /* ---------------- keyboard ---------------- */
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setMenu(null);
        dragRef.current = null;
        setWireDrag(null);
        setHoverPin(null);
        setSelected(null);
        return;
      }
      if ((e.key === "Delete" || e.key === "Backspace") && !isEditableTarget(e)) {
        const ids = effectiveSelectedIds();
        if (ids.length > 0) {
          e.preventDefault();
          if (ids.length === 1 && ids[0]) deleteNode(ids[0]);
          else deleteSelectedNodes();
          return;
        }
      }
      /* F = Fit View — never hijack typing in a field. */
      if (
        (e.key === "f" || e.key === "F")
        && !e.ctrlKey && !e.metaKey && !e.altKey && !isEditableTarget(e)
      ) {
        e.preventDefault();
        fitView();
        return;
      }
      /* Undo / redo / duplicate / comment group — never hijack typing. */
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !isEditableTarget(e)) {
        const key = e.key.toLowerCase();
        if (key === "z") {
          e.preventDefault();
          if (e.shiftKey) redoBlueprint();
          else undoBlueprint();
        } else if (key === "y") {
          e.preventDefault();
          redoBlueprint();
        } else if (key === "d") {
          e.preventDefault();
          duplicateNode();
        } else if (key === "g") {
          e.preventDefault();
          wrapSelectedInCommentGroup();
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedNodeId, deleteNode, deleteSelectedNodes, undoBlueprint, redoBlueprint, duplicateNode, effectiveSelectedIds, fitView, wrapSelectedInCommentGroup, setSelected]);

  /* ---------------- pointer starters ---------------- */
  const startNodeDrag = (e: React.PointerEvent, node: NodeInstance) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    const prevIds = effectiveSelectedIds();
    let memberIds: string[];
    if (e.shiftKey) {
      /* Shift+click toggles this node in the multi-selection, then drags the group. */
      const toggled = toggleSelection(node.id);
      memberIds = toggled.includes(node.id) ? toggled : [node.id];
    } else if (prevIds.includes(node.id) && prevIds.length > 1) {
      /* Dragging an existing multi-selection member moves the whole group. */
      setInternalSelected(node.id);
      props.onSelectedNodeChange?.(node.id);
      memberIds = prevIds;
    } else {
      setSelected(node.id);
      memberIds = [node.id];
    }
    const byId = new Map(graphRef.current.nodes.map((n) => [n.id, n]));
    dragRef.current = {
      kind: "node",
      id: node.id,
      startX: e.clientX,
      startY: e.clientY,
      orig: [node.position[0], node.position[1]],
      members: memberIds.map((id) => {
        const m = byId.get(id);
        return { id, orig: m ? ([m.position[0], m.position[1]] as [number, number]) : ([node.position[0], node.position[1]] as [number, number]) };
      }),
    };
  };

  /** Body click selection: Shift toggles, plain click selects (keeps group drags). */
  const handleNodePointerSelect = (e: React.PointerEvent, node: NodeInstance) => {
    if (e.button !== 0) return;
    if (e.shiftKey) {
      toggleSelection(node.id);
      return;
    }
    const ids = effectiveSelectedIds();
    if (ids.includes(node.id) && ids.length > 1) {
      setInternalSelected(node.id);
      props.onSelectedNodeChange?.(node.id);
    } else {
      setSelected(node.id);
    }
  };

  const startPinDrag = (
    e: React.PointerEvent,
    node: NodeInstance,
    pin: PinDef,
    direction: "Input" | "Output",
  ) => {
    e.stopPropagation();
    e.preventDefault();
    setSelected(node.id);
    const w = toWorld(e.clientX, e.clientY);
    const drag: Extract<DragState, { kind: "wire" }> = {
      kind: "wire",
      fromNode: node.id,
      fromPin: pin.id,
      fromType: pin.pin_type,
      fromDirection: direction,
      x: w.x,
      y: w.y,
    };
    dragRef.current = drag;
    setWireDrag(drag);
  };

  const onCanvasPointerDown = (e: React.PointerEvent<HTMLDivElement>) => {
    if (e.button === 2 && isEditableTarget(e)) return;
    if (menu) setMenu(null);
    if (arrangeOpen) setArrangeOpen(false);
    const target = e.target as HTMLElement;
    const onNode = target.closest<HTMLElement>(".bp-node");
    const onMenuEl = target.closest(".bp-menu");
    if (onMenuEl) return;
    if (e.button === 1 || e.button === 2 || !onNode) {
      if (e.button === 0 && onNode) return;
      dragRef.current = {
        kind: "pan",
        node: e.button === 2 && onNode ? nodeById.get(onNode.dataset.bpId ?? "") : undefined,
        startX: e.clientX,
        startY: e.clientY,
        panX: panRef.current.x,
        panY: panRef.current.y,
        button: e.button,
        moved: false,
      };
      if (e.button !== 0) e.preventDefault();
      if (e.button === 0) setSelected(null);
    }
  };

  const onCanvasContextMenu = (e: React.MouseEvent<HTMLDivElement>) => {
    if (isEditableTarget(e)) return;
    // Suppress the native menu. The UE-style menu opens on pointerup
    // of an unmoved right-click (see window pointerup handler), so that
    // right-dragging to pan does not also pop the menu open.
    e.preventDefault();
  };

  /* Like Grasshopper, search at a double-clicked blank point. Reuse the
     existing node menu instead of a separate search and placement path. */
  const onCanvasDoubleClick = (e: React.MouseEvent<HTMLDivElement>) => {
    if (e.button !== 0 || e.ctrlKey || e.metaKey || e.shiftKey || e.altKey ||
        (e.target !== e.currentTarget && e.target !== worldRef.current)) return;
    const rect = e.currentTarget.getBoundingClientRect();
    const point = toWorld(e.clientX, e.clientY);
    const pos = clampMenuPosition(e.clientX - rect.left, e.clientY - rect.top, rect.width, rect.height);
    menuOrigin.current = { x: e.clientX, y: e.clientY };
    setMenu({ ...pos, wx: point.x, wy: point.y });
    setMenuSearch("");
    setMenuCategory("All");
  };

  const openAddNodeMenu = () => {
    menuOrigin.current = null;
    const rect = containerRef.current?.getBoundingClientRect();
    const cx = rect ? rect.width / 2 : 320;
    const cy = rect ? rect.height / 2 : 200;
    const wx = (cx - panRef.current.x) / zoomRef.current;
    const wy = (cy - panRef.current.y) / zoomRef.current;
    const pos = clampMenuPosition(
      cx - 170,
      cy - 120,
      rect ? rect.width : cx * 2,
      rect ? rect.height : cy * 2,
    );
    setMenu({ x: pos.x, y: pos.y, wx, wy });
    setMenuSearch("");
    setMenuCategory("All");
  };

  const spawnNode = (spec: NodeSpec, wx: number, wy: number) => {
    const params: Record<string, PinValue> = {};
    spec.inputs.forEach((p) => {
      if (p.default_value) params[p.id] = cloneValue(p.default_value);
    });
    const node: NodeInstance = {
      id: uid("node"),
      kind: spec.kind,
      position: [Math.round(wx), Math.round(wy)],
      params,
      label: null,
    };
    onGraphChange({ ...graphRef.current, nodes: [...graphRef.current.nodes, node] });
    setSelected(node.id);
    setMenu(null);
  };

  /* P-3.5B: spawn a ribbon component at the visible canvas center, nudged
     so repeated clicks never stack exactly on top of each other. */
  const spawnNodeAtViewCenter = (spec: NodeSpec) => {
    const rect = containerRef.current?.getBoundingClientRect();
    const cw = rect?.width ?? 800;
    const ch = rect?.height ?? 600;
    let wx = (cw / 2 - panRef.current.x) / zoomRef.current - NODE_WIDTH / 2;
    let wy = (ch / 2 - panRef.current.y) / zoomRef.current - 70;
    const overlaps = (x: number, y: number) =>
      graphRef.current.nodes.some(
        (n) =>
          Math.abs(n.position[0] - x) < NODE_WIDTH + 16 &&
          Math.abs(n.position[1] - y) < 110,
      );
    let guard = 0;
    while (overlaps(wx, wy) && guard < 40) {
      wx += 28;
      wy += 28;
      guard += 1;
    }
    spawnNode(spec, wx, wy);
  };

  /* P-3.5B: blank-canvas starters drop a wired source -> target pair. */
  const spawnStarterPair = (
    sourceKind: string,
    sourceParams: Record<string, PinValue>,
    targetKind: string,
    targetParams: Record<string, PinValue>,
    fromPin: string | null,
    toPin: string,
  ) => {
    const sourceSpec = specByKindRef.current.get(sourceKind);
    const targetSpec = specByKindRef.current.get(targetKind);
    if (!sourceSpec || !targetSpec) return;
    const rect = containerRef.current?.getBoundingClientRect();
    const cw = rect?.width ?? 800;
    const ch = rect?.height ?? 600;
    const cx = (cw / 2 - panRef.current.x) / zoomRef.current;
    const cy = (ch / 2 - panRef.current.y) / zoomRef.current;
    const buildParams = (spec: NodeSpec, overrides: Record<string, PinValue>) => {
      const params: Record<string, PinValue> = {};
      spec.inputs.forEach((p) => {
        if (p.default_value) params[p.id] = cloneValue(p.default_value);
      });
      return { ...params, ...overrides };
    };
    const sourceNode: NodeInstance = {
      id: uid("node"),
      kind: sourceSpec.kind,
      position: [Math.round(cx - NODE_WIDTH - 40), Math.round(cy - 70)],
      params: buildParams(sourceSpec, sourceParams),
      label: null,
    };
    const targetNode: NodeInstance = {
      id: uid("node"),
      kind: targetSpec.kind,
      position: [Math.round(cx + 50), Math.round(cy - 70)],
      params: buildParams(targetSpec, targetParams),
      label: null,
    };
    const g = graphRef.current;
    const outPin = fromPin ?? sourceSpec.outputs[0]?.id;
    const wires =
      outPin && targetSpec.inputs.some((p) => p.id === toPin)
        ? [
            ...g.wires,
            {
              id: uid("wire"),
              from_node: sourceNode.id,
              from_pin: outPin,
              to_node: targetNode.id,
              to_pin: toPin,
            } as Wire,
          ]
        : g.wires;
    onGraphChange({ ...g, nodes: [...g.nodes, sourceNode, targetNode], wires });
    setSelected(targetNode.id);
  };

  const spawnSliderBoxStarter = () => {
    const sliderKind = specByKindRef.current.has("input.float") ? "input.float" : "input.float_slider";
    spawnStarterPair(
      sliderKind,
      { value: { kind: "Float", value: 12 } },
      "solid.box",
      { width: { kind: "Float", value: 12 } },
      null,
      "width",
    );
  };

  const spawnCircleExtrudeStarter = () => {
    spawnStarterPair(
      "curve.circle",
      { radius: { kind: "Float", value: 6 } },
      "solid.extrude",
      { direction: { kind: "Vec3", value: { x: 0, y: 0, z: 15 } } },
      "curve",
      "curve",
    );
  };

  const autoLayout = () => {
    /* Q-23B: DAG hierarchical layout — topological columns, left to right,
       generous spacing (columnGap 80 / rowGap 52 in the shared helper). */
    const g = graphRef.current;
    const positions = dagHierarchicalLayout(g.nodes, g.wires, {
      nodeWidth: NODE_WIDTH,
      columnGap: 80,
      rowGap: 52,
      originX: 48,
      originY: 36,
      heightForNode: (n) =>
        nodeHeightById.get(n.id) ??
        nodeHeight(specByKind.get(n.kind), n, connectedInputsByNodeId),
    });
    onGraphChange({
      ...g,
      nodes: g.nodes.map((n) => ({ ...n, position: positions.get(n.id) ?? n.position })),
    });
  };

  const saveJson = () => {
    const blob = new Blob([JSON.stringify(graph, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    const safe = (graph.name || "blueprint").replace(/[^\w\- ]+/g, "").trim().replace(/\s+/g, "_") || "blueprint";
    a.href = url;
    a.download = `${safe}.orbp`;
    document.body.appendChild(a);
    a.click();
    a.remove();
    URL.revokeObjectURL(url);
  };

  /* Q-23B: lazy Grasshopper import — the ghImport module (gzinflate +
     mapping tables) only loads when a file is actually picked/dropped, so
     it stays out of the entry chunk. Delegate the actual File so App can
     reserve the document before the first asynchronous read. */
  const importGhFile = useCallback(
    async (file: File) => {
      if (props.onImportGrasshopperFile) {
        await props.onImportGrasshopperFile(file);
        return;
      }
      try {
        const ghResult = await readGrasshopperFile(file);
        setGhImportNote(ghImportNotice(ghResult, language === "zh-CN") ??
          `${ghResult.graph.name}: ${ghResult.mappedCount} mapped`);
        onGraphChangeRef.current(ghResult.graph);
        setCommentGroups(ghResult.commentGroups);
        void onCompile();
      } catch (err) {
        setGhImportNote(
          `Import .gh/.ghx failed for ${file.name}: ${err instanceof Error ? err.message : String(err)}`,
        );
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [onCompile, setCommentGroups, language, props.onImportGrasshopperFile],
  );

  /* Q-29B2b: lazy Grasshopper .ghx export — ghExport (mapping tables + XML
     builder) only loads when the button is pressed, keeping it out of the
     entry chunk. */
  const exportGhx = useCallback(async () => {
    try {
      const mod = await import("../core/blueprint/ghExport");
      const res = mod.downloadBlueprintGhx(graph);
      const notice = mod.ghxCurveNotice(graph, language === "zh-CN");
      setGhImportNote(`Exported ${res.filename} (${res.nodeCount} nodes, ${res.wireCount} wires — Grasshopper .ghx)${notice ? " " + notice : ""}`);
    } catch (err) {
      setGhImportNote(`Export .ghx failed: ${err instanceof Error ? err.message : String(err)}`);
    }
  }, [graph, language]);

  /* ---------------- pin rendering ---------------- */
  const renderPin = (node: NodeInstance, pin: PinDef, direction: "Input" | "Output") => {
    const connected =
      direction === "Input"
        ? pinConnected(connectedInputsByNodeId, node.id, pin.id)
        : pinConnected(connectedOutputsByNodeId, node.id, pin.id);
    const isHover = hoverPin?.node === node.id && hoverPin?.pin === pin.id;
    const color = PIN_COLORS[pin.pin_type];
    const common = {
      className: [
        "bp-pin",
        direction === "Input" ? "bp-pin--in" : "bp-pin--out",
        pin.pin_type === "Exec" ? "bp-pin--exec" : "",
        connected ? "is-connected" : "",
        isHover ? "is-hover" : "",
      ]
        .filter(Boolean)
        .join(" "),
      title: `${pin.name} · ${pin.pin_type}${connected ? " · connected" : ""}`,
      "data-bp-pin": "1",
      "data-node-id": node.id,
      "data-pin-id": pin.id,
      "data-pin-type": pin.pin_type,
      "data-pin-dir": direction,
      onPointerDown: (e: React.PointerEvent) => startPinDrag(e, node, pin, direction),
    } as const;

    if (pin.pin_type === "Exec") {
      return (
        <button type="button" {...common} aria-label={`${pin.name} exec pin`}>
          <span className={`bp-pin-exec${connected ? " is-filled" : ""}`}>
            <span className="bp-pin-exec__inner" />
          </span>
        </button>
      );
    }
    return (
      <button type="button" {...common} aria-label={`${pin.name} ${pin.pin_type} pin`}>
        <span
          className="bp-pin-dot"
          style={{
            borderColor: color,
            background: connected ? color : "#12161d",
            boxShadow: isHover ? `0 0 0 3px ${color}55` : undefined,
          }}
        />
      </button>
    );
  };

  /* ---------------- inline controls ---------------- */
  /* Dedicated Float/Int Slider node body. These nodes expose no input pins,
     so the control lives directly in the body rather than on a pin row. */
  const renderSliderBody = (node: NodeInstance) => {
    const spec = specByKind.get(node.kind);
    const pin = spec?.outputs.find((p) => p.id === "value");
    const isInt = node.kind === "input.int_slider";
    let min = paramNumber(node, "min") ?? pinDefaultNumber(spec, "min") ?? 0;
    let max = paramNumber(node, "max") ?? pinDefaultNumber(spec, "max") ?? min + 100;
    if (!Number.isFinite(min)) min = 0;
    if (!Number.isFinite(max) || max <= min) max = min + 100;
    const val = pin ? numberValue(node, spec, pin, min) : min;
    const commit = (raw: number, mode?: "scrub") => {
      const clamped = Math.min(max, Math.max(min, raw));
      updateNodeParam(
        node.id,
        "value",
        isInt
          ? { kind: "Int", value: Math.round(clamped) }
          : { kind: "Float", value: clamped },
        mode,
      );
    };
    return (
      <div className="bp-slider-body" onPointerDown={(e) => e.stopPropagation()}>
        <div className="bp-slider-body__row">
          <NumericDraftInput
            value={val}
            isInt={isInt}
            className="bp-num-input bp-num-input--slider"
            ariaLabel={`${node.label || spec?.title || "Slider"} value`}
            title="Type a value, or drag the bar below (Shift = fine, Alt = coarse)"
            onCommit={commit}
          />
          <span className="bp-slider-readout">{isInt ? Math.round(val) : Number(val.toFixed(3))}</span>
        </div>
        <DragBar
          value={val}
          isInt={isInt}
          min={min}
          max={max}
          bounded
          ariaLabel={`${node.label || spec?.title || "Slider"} drag bar`}
          onChange={(value) => commit(value, "scrub")}
          onScrubEnd={props.onScrubEnd}
        />
        <div className="bp-slider-body__bounds">
          <NumericDraftInput
            value={min}
            isInt={isInt}
            className="bp-num-input bp-num-input--bound"
            ariaLabel={`${node.label || spec?.title || "Slider"} minimum`}
            title="Range minimum"
            onCommit={(v) =>
              updateNodeParam(node.id, "min", isInt ? { kind: "Int", value: Math.round(v) } : { kind: "Float", value: v })
            }
          />
          <span className="bp-slider-body__bounds-dash">…</span>
          <NumericDraftInput
            value={max}
            isInt={isInt}
            className="bp-num-input bp-num-input--bound"
            ariaLabel={`${node.label || spec?.title || "Slider"} maximum`}
            title="Range maximum"
            onCommit={(v) =>
              updateNodeParam(node.id, "max", isInt ? { kind: "Int", value: Math.round(v) } : { kind: "Float", value: v })
            }
          />
        </div>
      </div>
    );
  };

  const [lengthMessage, setLengthMessage] = useState<{ text: string } | null>(null);
  useEffect(() => {
    if (!lengthMessage) return;
    const timer = window.setTimeout(() => setLengthMessage(null), 4000);
    return () => window.clearTimeout(timer);
  }, [lengthMessage]);

  const renderControl = (node: NodeInstance, pin: PinDef) => {
    const lengthNotice = isLengthField(node.kind, pin.id) ? (cancelled: boolean) => {
      const zh = language === "zh-CN";
      setLengthMessage({ text: cancelled
        ? (zh ? "已取消，保留原长度。" : "Cancelled. Length unchanged.")
        : (zh ? "长度无效，已保留原值。请输入米数或带单位的长度，如 0.45 或 450mm。"
          : "Invalid length. Original kept. Enter metres or a length with units, e.g. 0.45 or 450mm.") });
    } : undefined;
    const spec = specByKind.get(node.kind);
    const stop = (e: React.PointerEvent) => e.stopPropagation();

    switch (pin.pin_type) {
      case "Float":
      case "Int": {
        const isInt = pin.pin_type === "Int";
        const val = numberValue(node, spec, pin, 0);
        const { min, max } = scrubRange(val, isInt, pinDefaultNumber(spec, pin.id) ?? 0);
        return (
          <div className="bp-control bp-control--num" onPointerDown={stop}>
            <NumericDraftInput
              value={val}
              isInt={isInt}
              lengthNotice={lengthNotice}
              ariaLabel={pin.name}
              onCommit={(v) =>
                updateNodeParam(node.id, pin.id, {
                  kind: isInt ? "Int" : "Float",
                  value: isInt ? Math.round(v) : v,
                } as PinValue)
              }
            />
            <DragBar
              value={val}
              isInt={isInt}
              min={min}
              max={max}
              ariaLabel={`${pin.name} drag bar`}
              onChange={(v) =>
                updateNodeParam(node.id, pin.id, {
                  kind: isInt ? "Int" : "Float",
                  value: v,
                } as PinValue)
              }
              onReset={() =>
                updateNodeParam(node.id, pin.id, {
                  kind: isInt ? "Int" : "Float",
                  value: pinDefaultNumber(spec, pin.id) ?? 0,
                } as PinValue)
              }
            />
          </div>
        );
      }
      case "Bool": {
        const cur = node.params[pin.id];
        const val = cur && cur.kind === "Bool" ? cur.value : pin.default_value?.kind === "Bool" ? pin.default_value.value : false;
        return (
          <div className="bp-control" onPointerDown={stop}>
            <button
              type="button"
              className={`bp-bool-toggle${val ? " is-on" : ""}`}
              onClick={() => updateNodeParam(node.id, pin.id, { kind: "Bool", value: !val })}
              aria-pressed={val}
            >
              <span className="bp-bool-toggle__knob" />
              {val ? "True" : "False"}
            </button>
          </div>
        );
      }
      case "String": {
        const cur = node.params[pin.id];
        const val = cur && cur.kind === "String" ? cur.value : pin.default_value?.kind === "String" ? pin.default_value.value : "";
        return (
          <div className="bp-control" onPointerDown={stop}>
            <input
              type="text"
              className="bp-text-input"
              value={val}
              onChange={(e) => updateNodeParam(node.id, pin.id, { kind: "String", value: e.target.value })}
              onKeyDown={(e) => e.stopPropagation()}
              aria-label={pin.name}
            />
          </div>
        );
      }
      case "Vec3": {
        const cur = node.params[pin.id];
        const vec =
          cur && cur.kind === "Vec3"
            ? cur.value
            : pin.default_value?.kind === "Vec3"
              ? pin.default_value.value
              : { x: 0, y: 0, z: 0 };
        const setAxis = (key: "x" | "y" | "z", v: number) =>
          updateNodeParam(node.id, pin.id, { kind: "Vec3", value: { ...vec, [key]: v } });
        const axis = (key: "x" | "y" | "z") => {
          const v = Number.isFinite(vec[key]) ? vec[key] : 0;
          const { min, max } = axisScrubRange(v);
          return (
            <div key={key} className={`bp-vec-axis is-${key}`}>
              <AxisScrubLabel axis={key} value={v} onChange={(nv) => setAxis(key, nv)} />
              <NumericDraftInput
                value={v}
                className="bp-vec-input"
                lengthNotice={lengthNotice}
                ariaLabel={`${pin.name} ${key}`}
                title={`${pin.name} ${key.toUpperCase()} — drag ${key.toUpperCase()} to scrub`}
                onCommit={(nv) => setAxis(key, nv)}
              />
              <DragBar
                value={v}
                min={min}
                max={max}
                ariaLabel={`${pin.name} ${key} drag bar`}
                onChange={(nv) => setAxis(key, nv)}
              />
            </div>
          );
        };
        return (
          <div className="bp-control bp-control--vec3" onPointerDown={stop}>
            {axis("x")}
            {axis("y")}
            {axis("z")}
          </div>
        );
      }
      default:
        return null;
    }
  };

  /* ---------------- menu ---------------- */
  const menuIndex = useMemo(() => buildNodeMenuSearch(catalog), [catalog]);
  const { menuGroups, menuCategoryCounts, menuMatchTotal } = useMemo(() => {
    const { matches: searchMatches, exact } = menuIndex.query(menuSearch);
    const counts = new Map<NodeCategory, number>(CATEGORY_ORDER.map((cat) => [cat, 0]));
    searchMatches.forEach((s) => counts.set(s.category, (counts.get(s.category) ?? 0) + 1));
    const preferred = exact.filter(s => menuCategory === "All" || menuCategory === s.category);
    const preferredSet = new Set(preferred);
    const groups: { cat: NodeCategory | null; specs: NodeSpec[] }[] = CATEGORY_ORDER.filter(
      (cat) => menuCategory === "All" || menuCategory === cat,
    )
      .map((cat) => ({
        cat,
        specs: searchMatches.filter((s) => s.category === cat && !preferredSet.has(s)),
      }))
      .filter((g) => g.specs.length > 0);
    if (preferred.length) groups.unshift({ cat: null, specs: preferred });
    return { menuGroups: groups, menuCategoryCounts: counts, menuMatchTotal: searchMatches.length };
  }, [menuIndex, menuSearch, menuCategory]);

  const bgStyle: React.CSSProperties = gridBackground(pan, zoom);

  /* ---------------- viewport culling ---------------- */
  /* Only nodes/wires intersecting the (overscanned) viewport are put in
     the DOM; everything else is skipped with an O(1) rect test against
     cached heights/anchors. Forced-visible: the selection, the hovered
     pin/wire endpoints, an in-progress wire source and any node being
     dragged — these must never vanish mid-gesture. A null viewport
     (container size not measured yet) renders the whole graph. */
  const viewportRect = visibleWorldRect(pan, zoom, containerSize, VIEWPORT_OVERSCAN_PX);
  const forcedVisibleNodeIds = new Set<string>();
  if (selectedNodeId) forcedVisibleNodeIds.add(selectedNodeId);
  for (const id of selectedIds) forcedVisibleNodeIds.add(id);
  if (hoverPin) forcedVisibleNodeIds.add(hoverPin.node);
  if (wireDrag) forcedVisibleNodeIds.add(wireDrag.fromNode);
  if (hoverWire) {
    const hw = wireById.get(hoverWire);
    if (hw) {
      forcedVisibleNodeIds.add(hw.from_node);
      forcedVisibleNodeIds.add(hw.to_node);
    }
  }
  const activeDrag = dragRef.current;
  if (activeDrag?.kind === "node") {
    forcedVisibleNodeIds.add(activeDrag.id);
    for (const m of activeDrag.members ?? []) forcedVisibleNodeIds.add(m.id);
  }
  const visibleNodeIds = new Set<string>();
  for (const node of graph.nodes) {
    if (
      forcedVisibleNodeIds.has(node.id) ||
      isNodeInViewport(
        node,
        nodeHeightById.get(node.id) ?? estimatedNodeHeight(node),
        viewportRect,
        NODE_WIDTH,
      )
    ) {
      visibleNodeIds.add(node.id);
    }
  }

  const vacantCurve = (n: NodeInstance | undefined): n is NodeInstance =>
    isEmptyCurveSlot(n) && !connectedInputsByNodeId.has(n.id);
  const selectedSlot = selectedNodeId ? nodeById.get(selectedNodeId) : undefined;
  const getInputAnchor = (node: NodeInstance, pinId: string) =>
    pinAnchorCache.inputs.get(anchorCacheKey(node.id, pinId)) ??
    inputAnchor(specByKind.get(node.kind), node, pinId, connectedInputsByNodeId);
  const getOutputAnchor = (node: NodeInstance, pinId: string) =>
    pinAnchorCache.outputs.get(anchorCacheKey(node.id, pinId)) ??
    outputAnchor(specByKind.get(node.kind), node, pinId);

  return (
    <div className="bp-root">
      {/* ---------- Toolbar ---------- */}
      <div className="bp-toolbar">
        <button
          type="button"
          className="bp-btn bp-btn--compile"
          style={{ padding: "3px 7px", fontSize: 11 }}
          onClick={() => void onCompile()}
          disabled={compiling}
          title="Compile / Build blueprint (Ctrl+B)"
        >
          {compiling ? <Hammer size={14} className="spin" /> : <Play size={14} />}
          {compiling ? t(language, "blueprint.building", "Building…") : t(language, "blueprint.build", "Compile")}
        </button>

        <button
          type="button"
          style={{ padding: "3px 7px", fontSize: 11 }}
          className={`bp-switch${autoEval ? " is-on" : ""}`}
          role="switch"
          aria-checked={autoEval}
          onClick={() => onAutoEvalChange(!autoEval)}
          title="Re-evaluate automatically when parameters change"
        >
          <span className="bp-switch__track">
            <span className="bp-switch__knob" />
          </span>
          Auto-Eval {t(language, "bp.autoEval", "")}
        </button>

        {canInsertGuardrailExample(graph,catalog) && commentGroups.length===0 && (
          <button
            type="button"
            className="bp-btn"
            disabled={compiling}
            title={language === "zh-CN" ? "在空白蓝图中载入可编辑栏杆，不烘焙几何" : "Load an editable guardrail into this empty blueprint, without baking geometry"}
            onClick={() => {
              const example=createGuardrailExample(graphRef.current,catalog);
              if(!example || commentGroups.length) return;
              setSelected(null);
              onGraphChangeRef.current(example);
              void onCompile();
            }}
          >
            {language === "zh-CN" ? "栏杆示例" : "Guardrail Example"}
          </button>
        )}

        {nextUnmapped && (
          <button
            type="button"
            className="bp-btn"
            style={{ padding: "3px 7px", fontSize: 11 }}
            title={`${nextUnmapped.label || nextUnmapped.kind} · ${nextUnmapped.id}`}
            onClick={() => {
              const rect = containerRef.current?.getBoundingClientRect();
              if (!rect?.width || !rect.height) return;
              const height = nodeHeight(specByKind.get(nextUnmapped.kind), nextUnmapped, connectedInputsByNodeId);
              const fit = computeFitTransform([nextUnmapped], rect.width, rect.height, {
                padding: 24, minZoom: 0.10, maxZoom: 1, heights: new Map([[nextUnmapped.id, height]]),
              });
              setSelected(nextUnmapped.id);
              commitViewport({ x: fit.x, y: fit.y }, fit.zoom);
            }}
          >
            {language === "zh-CN" ? "定位未映射组件" : "Find unmapped"} ({unmapped.length})
          </button>
        )}

        {props.onFillCurveSlot && selectedIds.length <= 1 && vacantCurve(selectedSlot) && (
          <button
            type="button"
            className="bp-btn"
            onClick={() => props.onFillCurveSlot?.(selectedSlot)}
            title={language === "zh-CN"
              ? "把当前选中直线或多段线的场景坐标复制到此空曲线节点，不建立外部链接"
              : "Copy the selected scene line or polyline into this empty curve node once; no external link"}
          >
            {language === "zh-CN" ? "复制选中曲线" : "Copy Selected Curve"}
          </button>
        )}
        <button
          type="button"
          className="bp-btn"
          data-testid="bp-bake-btn"
          style={{
            padding: "3px 7px",
            fontSize: 11,
            background: props.onBakeToScene
              ? "linear-gradient(180deg, #fbbf24, #d97706)"
              : undefined,
            borderColor: props.onBakeToScene ? "rgba(251,191,36,0.65)" : undefined,
            color: props.onBakeToScene ? "#2b1600" : undefined,
            opacity: props.onBakeToScene ? 1 : 0.55,
          }}
          disabled={!props.onBakeToScene || !selectedNodeId || selectedIds.length > 1 || compiling}
          onClick={() => selectedNodeId && props.onBakeToScene?.({kind:"node",nodeId:selectedNodeId})}
          title={language === "zh-CN" ? "仅烘焙一个选中节点的当前输出" : "Bake only the selected node's current outputs"}
        >
          <Flame size={14} /> {language === "zh-CN" ? "烘焙选中" : "Bake Selected"}
        </button>
        <button
          type="button"
          className="bp-btn"
          data-testid="bp-bake-all-btn"
          style={{padding:"3px 7px",fontSize:11}}
          disabled={!props.onBakeToScene || compiling}
          onClick={() => props.onBakeToScene?.({kind:"all"})}
          title={language === "zh-CN" ? "烘焙全部当前预览" : "Bake all current previews"}
        >
          {language === "zh-CN" ? "烘焙全部" : "Bake All"}
        </button>

        <button
          type="button"
          className="bp-btn"
          style={{ padding: "3px 7px", fontSize: 11 }}
          onClick={undoBlueprint}
          disabled={!ownsHistory() || history.past.length === 0}
          title="Undo (Ctrl+Z)"
          aria-label="Undo"
        >
          <Undo2 size={14} />
        </button>
        <button
          type="button"
          className="bp-btn"
          style={{ padding: "3px 7px", fontSize: 11 }}
          onClick={redoBlueprint}
          disabled={!ownsHistory() || history.future.length === 0}
          title="Redo (Ctrl+Y)"
          aria-label="Redo"
        >
          <Redo2 size={14} />
        </button>
        <div style={{ position: "relative", display: "inline-flex" }}>
          <button
            type="button"
            className="bp-btn"
            style={{ padding: "3px 7px", fontSize: 11 }}
            aria-haspopup="menu"
            aria-expanded={arrangeOpen}
            onClick={() => setArrangeOpen((v) => !v)}
            title="Arrange actions"
          >
            Arrange ▾
          </button>
          {arrangeOpen && (
            <div
              role="menu"
              style={{
                position: "absolute",
                top: "calc(100% + 4px)",
                left: 0,
                zIndex: 50,
                minWidth: 160,
                display: "flex",
                flexDirection: "column",
                gap: 2,
                padding: 4,
                background: "#1e293b",
                border: "1px solid rgba(255,255,255,0.14)",
                borderRadius: 6,
                boxShadow: "0 8px 24px rgba(0,0,0,0.45)",
              }}
            >
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { duplicateNode(); setArrangeOpen(false); }}
                disabled={!selectedNodeId}
                title="Duplicate selected node (Ctrl+D)"
                aria-label="Duplicate node"
              >
                <Copy size={14} /> Duplicate
              </button>
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { wrapSelectedInCommentGroup(); setArrangeOpen(false); }}
                disabled={selectedIds.length === 0 && !selectedNodeId}
                title="Wrap selected nodes in a UE comment box (Ctrl+G)"
              >
                Comment Box
              </button>
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { applyAlign("left"); setArrangeOpen(false); }}
                disabled={(selectedIds.length > 0 ? selectedIds.length : selectedNodeId ? 1 : 0) < 2}
                title="Align selected nodes to the leftmost X (Shift+click to multi-select)"
              >
                Align Left
              </button>
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { applyAlign("top"); setArrangeOpen(false); }}
                disabled={(selectedIds.length > 0 ? selectedIds.length : selectedNodeId ? 1 : 0) < 2}
                title="Align selected nodes to the topmost Y (Shift+click to multi-select)"
              >
                Align Top
              </button>
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { applyAlign("distribute"); setArrangeOpen(false); }}
                disabled={(selectedIds.length > 0 ? selectedIds.length : selectedNodeId ? 1 : 0) < 3}
                title="Distribute selected nodes evenly horizontally (needs 3+)"
              >
                Distribute
              </button>
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { saveJson(); setArrangeOpen(false); }}
                title="Download graph as .orbp JSON"
              >
                <Save size={14} /> {t(language, "blueprint.export", "Save .orbp")}
              </button>
            </div>
          )}
        </div>
        <button
          type="button"
          className="bp-btn"
          style={{ padding: "3px 7px", fontSize: 11 }}
          onClick={fitView}
          title="Fit whole graph in view (F)"
        >
          Fit View
        </button>

        <span className="bp-toolbar__spacer" />

        <button type="button" className="bp-btn" style={{ padding: "3px 7px", fontSize: 11 }} onClick={openAddNodeMenu} title="Add a node (or right-click the canvas)">
          <Plus size={14} /> {t(language, "blueprint.addNode", "Add Node")}
        </button>
        <button type="button" className="bp-btn" style={{ padding: "3px 7px", fontSize: 11 }} onClick={autoLayout} title="Arrange nodes left-to-right by wire depth">
          <LayoutGrid size={14} /> {t(language, "bp.autoLayout", "Auto-Layout")}
        </button>
        <button
          type="button"
          className="bp-btn"
          style={{ padding: "3px 7px", fontSize: 11 }}
          onClick={() => ghFileInputRef.current?.click()}
          title="Import a Grasshopper .gh / .ghx file (or drop one onto the canvas)"
        >
          <Upload size={14} /> Import .gh/.ghx
        </button>
        <button type="button" className="bp-btn" style={{ padding: "3px 7px", fontSize: 11 }} data-testid="bp-export-ghx-btn" onClick={exportGhx} title="Export Blueprint as Grasshopper .ghx XML">Export .ghx</button>
        <button
          type="button"
          style={{ padding: "3px 7px", fontSize: 11 }}
          className={`bp-btn${showMinimap ? " is-on" : ""}`}
          aria-pressed={showMinimap}
          onClick={() => setShowMinimap((v) => !v)}
          title="Toggle the interactive minimap (bottom-right)"
        >
          Minimap
        </button>
        <input
          ref={ghFileInputRef}
          type="file"
          accept=".gh,.ghx"
          aria-label="Import Grasshopper .gh or .ghx file"
          style={{ display: "none" }}
          onChange={(e) => {
            const file = e.target.files?.[0];
            e.target.value = "";
            if (file) void importGhFile(file);
          }}
        />
      </div>

      {/* ---------- Grasshopper component ribbon (P-3.5B) ---------- */}
      <div
        data-testid="gh-component-ribbon"
        style={{
          flex: "none",
          display: "flex",
          flexDirection: "column",
          background: "linear-gradient(180deg, #1c2028, #15181e)",
          borderBottom: "1px solid rgba(255,255,255,0.12)",
          fontSize: 11,
          userSelect: "none",
        }}
      >
        <div
          role="tablist"
          aria-label="Grasshopper component ribbon"
          style={{
            display: "flex",
            alignItems: "center",
            gap: 2,
            padding: "3px 8px 0",
            overflowX: "auto",
            minHeight: 24,
          }}
        >
          {GH_RIBBON_TABS.map((tab) => {
            const active = tab.id === ribbonTab;
            return (
              <button
                key={tab.id}
                type="button"
                role="tab"
                aria-selected={active}
                onClick={() => setRibbonTab(tab.id)}
                title={`${tab.label} (${tab.labelZh})`}
                style={{
                  padding: "3px 10px",
                  borderRadius: "6px 6px 0 0",
                  border: active
                    ? "1px solid rgba(255,255,255,0.18)"
                    : "1px solid transparent",
                  borderBottom: active ? "1px solid #242a34" : "1px solid transparent",
                  background: active ? "#242a34" : "transparent",
                  color: active ? "#f8fafc" : "#94a3b8",
                  fontSize: 11,
                  fontWeight: 600,
                  cursor: "pointer",
                  whiteSpace: "nowrap",
                  lineHeight: "14px",
                  flex: "none",
                }}
              >
                {language === "zh-CN" ? tab.labelZh : tab.label}
              </button>
            );
          })}
          <button
            type="button"
            onClick={() => setRibbonCollapsed((v) => !v)}
            aria-label={ribbonCollapsed ? "Expand component ribbon" : "Collapse component ribbon"}
            title={ribbonCollapsed ? "Expand component ribbon" : "Collapse component ribbon"}
            style={{
              marginLeft: "auto",
              flex: "none",
              padding: "2px 8px",
              background: "transparent",
              border: "none",
              color: "#94a3b8",
              cursor: "pointer",
              fontSize: 12,
              lineHeight: "14px",
            }}
          >
            {ribbonCollapsed ? "▾" : "▴"}
          </button>
        </div>
        {!ribbonCollapsed && (
          <div
            style={{
              display: "flex",
              flexWrap: "wrap",
              alignItems: "flex-start",
              alignContent: "flex-start",
              gap: "8px 14px",
              padding: "5px 8px 6px",
              maxHeight: 148,
              overflowY: "auto",
              overflowX: "hidden",
            }}
          >
            {(() => {
              const groupDefs: Array<{
                id: string;
                en: string;
                zh: string;
                icon: string;
                tokens: string[];
                specs: typeof ribbonSpecs;
              }> = [
                {
                  id: "affine",
                  en: "Affine",
                  zh: "仿射变换",
                  icon: "⧉",
                  tokens: ["scale", "scale_xyz", "shear"],
                  specs: [],
                },
                {
                  id: "array",
                  en: "Array",
                  zh: "阵列",
                  icon: "▦",
                  tokens: ["linear_array", "polar_array"],
                  specs: [],
                },
                {
                  id: "euclidean",
                  en: "Euclidean",
                  zh: "欧氏变换",
                  icon: "✥",
                  tokens: ["move", "rotate_z", "rotate_axis", "mirror", "orient"],
                  specs: [],
                },
                {
                  id: "morph",
                  en: "Morph",
                  zh: "变形",
                  icon: "∿",
                  tokens: ["twist", "taper", "bend", "stretch"],
                  specs: [],
                },
                {
                  id: "util",
                  en: "Util",
                  zh: "工具",
                  icon: "•",
                  tokens: [],
                  specs: [],
                },
              ];
              const utilGroup = groupDefs[groupDefs.length - 1]!;
              const namespaceGroups = new Map<string, (typeof groupDefs)[number]>();
              for (const spec of ribbonSpecs) {
                const kind = spec.kind.toLowerCase();
                const dotIndex = kind.indexOf(".");
                const first = dotIndex === -1 ? kind : kind.slice(0, dotIndex);
                const second =
                  dotIndex === -1 ? undefined : kind.slice(dotIndex + 1).split(".")[0];
                // transform.*: classify only by the exact second segment
                // (e.g. scale_xyz of transform.scale_xyz); the "transform"
                // prefix itself must never match a group. Bare (undotted)
                // kinds are matched by their whole kind.
                if (first === "transform" || dotIndex === -1) {
                  const segment = first === "transform" ? (second ?? "") : kind;
                  const group =
                    groupDefs.find(
                      (def) => def.tokens.length > 0 && def.tokens.includes(segment),
                    ) ?? utilGroup;
                  group.specs.push(spec);
                  continue;
                }
                if (ribbonTab === "Transform") {
                  utilGroup.specs.push(spec);
                  continue;
                }
                // Other tabs: subgroup by the first dotted namespace
                // (solid, curve, nurbs, input, …) instead of dumping
                // everything into Util; unmatched/undotted kinds above
                // still fall through to the Util catch-all.
                let namespaceGroup = namespaceGroups.get(first);
                if (!namespaceGroup) {
                  const label = `${first.charAt(0).toUpperCase()}${first.slice(1)}`.replace(
                    /_/g,
                    " ",
                  );
                  namespaceGroup = {
                    id: first,
                    en: label,
                    zh: label,
                    icon: "•",
                    tokens: [],
                    specs: [],
                  };
                  namespaceGroups.set(first, namespaceGroup);
                  groupDefs.splice(groupDefs.length - 1, 0, namespaceGroup);
                }
                namespaceGroup.specs.push(spec);
              }
              return groupDefs
                .filter((group) => group.specs.length > 0)
                .map((group) => (
                  <div
                    key={group.id}
                    style={{
                      display: "flex",
                      flexDirection: "column",
                      gap: 3,
                      flex: "1 1 150px",
                      minWidth: 0,
                      maxWidth: 280,
                    }}
                  >
                    <span
                      style={{
                        color: "#64748b",
                        fontSize: 9,
                        fontWeight: 700,
                        letterSpacing: 0.6,
                        lineHeight: "12px",
                        textTransform: "uppercase",
                        whiteSpace: "nowrap",
                      }}
                    >
                      {language === "zh-CN" ? group.zh : group.en}
                    </span>
                    <div
                      style={{
                        display: "flex",
                        flexWrap: "wrap",
                        alignItems: "center",
                        gap: 4,
                        minWidth: 0,
                      }}
                    >
                      {group.specs.map((spec) => (
                        <button
                          key={`${group.id}:${spec.kind}`}
                          type="button"
                          onClick={() => spawnNodeAtViewCenter(spec)}
                          title={`${getReadableNodeTitle({ kind: spec.kind }, spec, language)} (${spec.kind})\n${specPinSummary(spec)}`}
                          style={{
                            flex: "0 1 auto",
                            display: "inline-flex",
                            alignItems: "center",
                            gap: 4,
                            maxWidth: "100%",
                            minWidth: 0,
                            padding: "2px 6px",
                            borderRadius: 5,
                            borderTop: `2px solid ${CATEGORY_COLORS[spec.category]}`,
                            borderLeft: `2px solid ${CATEGORY_COLORS[spec.category]}`,
                            borderRight: "1px solid rgba(255,255,255,0.10)",
                            borderBottom: "1px solid rgba(255,255,255,0.10)",
                            background: "#20252e",
                            color: "#dbe4ee",
                            fontSize: 11,
                            fontWeight: 600,
                            cursor: "pointer",
                            lineHeight: "14px",
                          }}
                        >
                          <span
                            aria-hidden="true"
                            style={{
                              color: CATEGORY_COLORS[spec.category],
                              fontSize: 11,
                              lineHeight: 1,
                              flex: "none",
                            }}
                          >
                            {group.icon}
                          </span>
                          <span
                            style={{
                              minWidth: 0,
                              overflow: "hidden",
                              textOverflow: "ellipsis",
                              whiteSpace: "nowrap",
                            }}
                          >
                            {getReadableNodeTitle({ kind: spec.kind }, spec, language)}
                          </span>
                        </button>
                      ))}
                    </div>
                  </div>
                ));
            })()}
            {ribbonSpecs.length === 0 && (
              <span style={{ color: "#64748b", fontSize: 11 }}>
                {language === "zh-CN" ? "此分类暂无组件" : "No components in this tab"}
              </span>
            )}
          </div>
        )}
      </div>

      {/* ---------- Canvas ---------- */}
      <div
        className="bp-canvas"
        ref={containerRef}
        style={{
          ...bgStyle,
          outline: ghDragOver ? "2px dashed #38bdf8" : undefined,
          outlineOffset: ghDragOver ? -6 : undefined,
        }}
        onPointerDown={onCanvasPointerDown}
        onDoubleClick={onCanvasDoubleClick}
        onContextMenu={onCanvasContextMenu}
        onDragOver={(e) => {
          if ([...e.dataTransfer.types].includes("Files")) {
            e.preventDefault();
            setGhDragOver(true);
          }
        }}
        onDragLeave={() => setGhDragOver(false)}
        onDrop={(e) => {
          const ghFile = [...e.dataTransfer.files].find((f) => /\.(gh|ghx)$/i.test(f.name));
          setGhDragOver(false);
          if (!ghFile) return;
          e.preventDefault();
          void importGhFile(ghFile);
        }}
      >
        {lengthMessage && (
          <div role="status" style={{
            position: "absolute", top: 8, left: 8, right: 8, zIndex: 20,
            pointerEvents: "none", padding: "6px 10px", fontSize: 12,
            background: "var(--bg-3)", color: "var(--text-1)",
          }}>{lengthMessage.text}</div>
        )}
        <div
          className="bp-world"
          ref={worldRef}
          style={{ transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})` }}
        >
          {commentGroups.map((group) => {
            if (
              viewportRect &&
              !rectsIntersect(
                { x: group.x, y: group.y, width: group.width, height: group.height },
                viewportRect,
              )
            ) {
              return null;
            }
            return (
            <div
              key={group.id}
              data-bp-comment-group={group.id}
              style={{
                position: "absolute",
                left: group.x,
                top: group.y,
                width: group.width,
                height: group.height,
                border: `1.5px solid ${group.color}cc`,
                background: "rgba(240, 196, 56, 0.10)",
                borderRadius: 10,
                pointerEvents: "none",
                zIndex: 0,
              }}
            >
              <div
                style={{
                  display: "flex",
                  alignItems: "center",
                  gap: 6,
                  padding: "3px 8px",
                  fontSize: 12,
                  fontWeight: 600,
                  color: "#ffe9a8",
                  pointerEvents: "auto",
                  cursor: "pointer",
                }}
                title={`${group.label} · ${group.nodeIds.length} node(s) — click to select group`}
                onPointerDown={(e) => {
                  e.stopPropagation();
                  if (e.button === 0) {
                    setSelectedIds([...group.nodeIds]);
                    const first = group.nodeIds[0];
                    if (first) {
                      setInternalSelected(first);
                      props.onSelectedNodeChange?.(first);
                    }
                  }
                }}
              >
                <span>{group.label}</span>
                <span style={{ opacity: 0.75, fontWeight: 400 }}>({group.nodeIds.length})</span>
                <button
                  type="button"
                  aria-label={`Remove comment group ${group.label}`}
                  title="Remove comment box"
                  style={{
                    marginLeft: "auto",
                    border: "none",
                    background: "transparent",
                    color: "#ffe9a8",
                    cursor: "pointer",
                    padding: 0,
                    lineHeight: 1,
                  }}
                  onPointerDown={(e) => e.stopPropagation()}
                  onClick={(e) => {
                    e.stopPropagation();
                    setCommentGroups((prev) => prev.filter((g) => g.id !== group.id));
                  }}
                >
                  <X size={12} />
                </button>
              </div>
            </div>
            );
          })}
          <svg className="bp-wires" aria-hidden="true">
            {graph.wires.map((w) => {
              const fromNode = nodeById.get(w.from_node);
              const toNode = nodeById.get(w.to_node);
              if (!fromNode || !toNode) return null;
              const a = getOutputAnchor(fromNode, w.from_pin);
              const b = getInputAnchor(toNode, w.to_pin);
              /* Cull by the bezier control-box: a wire crossing the
                 viewport with both endpoints offscreen stays visible,
                 a wholly offscreen wire costs one O(1) test. */
              if (hoverWire !== w.id && !isWireInViewport(a, b, viewportRect)) return null;
              const fromSpec = specByKind.get(fromNode.kind);
              const toSpec = specByKind.get(toNode.kind);
              const d = bezierPath(a.x, a.y, b.x, b.y);
              const fromPin = pinLookupByKind.get(fromNode.kind)?.outputs.get(w.from_pin);
              const pType: PinType = fromPin?.pin_type ?? "Geometry";
              const color = PIN_COLORS[pType];
              const isExec = pType === "Exec";
              const isHover = hoverWire === w.id;
              /* Q-23B: data-flow dimming + hover tooltip text (native <title>
                 plus the pill rendered below the world layer). */
              const inFlow = !dataFlowHighlight.active || dataFlowHighlight.wireIds.has(w.id);
              const toPin = pinLookupByKind.get(toNode.kind)?.inputs.get(w.to_pin);
              const wireTitle = `${getReadableNodeTitle(fromNode, fromSpec, language)} · ${
                fromPin?.name ?? w.from_pin
              } (${pType}) → ${getReadableNodeTitle(toNode, toSpec, language)} · ${
                toPin?.name ?? w.to_pin
              } (${pType})`;
              return (
                <g key={w.id}>
                  <title>{wireTitle}</title>
                  <path
                    d={d}
                    className="bp-wire-hit"
                    onPointerDown={(e) => e.stopPropagation()}
                    onClick={(e) => {
                      e.stopPropagation();
                      onGraphChange({
                        ...graphRef.current,
                        wires: graphRef.current.wires.filter((x) => x.id !== w.id),
                      });
                    }}
                    onMouseEnter={() => setHoverWire(w.id)}
                    onMouseLeave={() => setHoverWire(null)}
                  />
                  <path
                    d={d}
                    className={`bp-wire${isExec ? " bp-wire--exec" : ""}`}
                    style={{
                      stroke: isExec ? "#f5f7fa" : color,
                      strokeWidth: isExec
                        ? isHover || inFlow
                          ? 5
                          : 3.5
                        : isHover
                          ? 4.5
                          : inFlow && dataFlowHighlight.active
                            ? 4
                            : 3,
                      opacity: isHover ? 1 : inFlow ? 0.92 : 0.15,
                      strokeDasharray: LIST_TYPES.includes(pType) ? "7 4" : undefined,
                    }}
                  />
                </g>
              );
            })}

            {wireDrag && (() => {
              const node = nodeById.get(wireDrag.fromNode);
              if (!node) return null;
              const a =
                wireDrag.fromDirection === "Output"
                  ? getOutputAnchor(node, wireDrag.fromPin)
                  : getInputAnchor(node, wireDrag.fromPin);
              return (
                <path
                  d={bezierPath(a.x, a.y, wireDrag.x, wireDrag.y)}
                  className="bp-wire bp-wire--preview"
                  style={{ stroke: PIN_COLORS[wireDrag.fromType] }}
                />
              );
            })()}
          </svg>

          {graph.nodes.map((node) => {
            if (!visibleNodeIds.has(node.id)) return null;
            const spec = specByKind.get(node.kind);
            const isSelected = node.id === selectedNodeId || selectedIds.includes(node.id);
            const badge = badges.get(node.id);
            /* Q-23B readability: bilingual title + semantic subtitle +
               one-line parameter capsule on every node. */
            const readableTitle = getReadableNodeTitle(node, spec, language);
            const subtitle = props.onFillCurveSlot && vacantCurve(node)
              ? (language === "zh-CN" ? "先选 CAD 曲线，再点此节点选「复制选中曲线」" : "Select CAD curve → click this node → Copy")
              : semanticSubtitle(node, spec, language);
            const capsule = parameterSummary(node, spec, language);
            const flowState = dataFlowHighlight.upstreamNodeIds.has(node.id)
              ? "upstream"
              : dataFlowHighlight.downstreamNodeIds.has(node.id)
                ? "downstream"
                : isSelected
                  ? "selected"
                  : "other";
            const flowDimmed = dataFlowHighlight.active && !dataFlowHighlight.nodeIds.has(node.id);
            /* P-3.5B: Grasshopper preview eye (only for geometry-producing nodes). */
            const canPreviewNode = supportsViewportPreview(spec);
            const previewOff = canPreviewNode && (node as PreviewableNode).preview === false;
            return (
              <div
                key={node.id}
                className={`bp-node${isSelected ? " is-selected" : ""}${badge ? badge.error ? " is-error" : " is-warning" : ""}`}
                data-bp-id={node.id}
                data-bp-flow={flowState}
                style={{
                  left: node.position[0],
                  top: node.position[1],
                  width: NODE_WIDTH,
                  opacity: flowDimmed ? 0.45 : previewOff ? 0.68 : 1,
                  outline: flowDimmed
                    ? undefined
                    : flowState === "upstream"
                      ? "1.5px solid #38bdf8"
                      : flowState === "downstream"
                        ? "1.5px solid #a78bfa"
                        : undefined,
                  outlineOffset: 1,
                }}
                onPointerDown={(e) => handleNodePointerSelect(e, node)}
              >
                <div
                  className="bp-node__header"
                  style={{ background: spec ? CATEGORY_GRADIENTS[spec.category] : "#3a4654" }}
                  title={`${node.kind}${spec ? ` — ${spec.description}` : ""}`}
                  onPointerDown={(e) => startNodeDrag(e, node)}
                >
                  <span className="bp-node__title">{readableTitle}</span>
                  {spec?.is_pure && <span className="bp-node__badge">PURE</span>}
                  {!spec?.is_pure && spec && <span className="bp-node__badge bp-node__badge--exec">EXEC</span>}
                  {badge && (
                    <span className={`bp-node__badge bp-node__badge--${badge.error ? "err" : "warn"}`} title={badge.title}>
                      {badge.error ? "ERR" : "WARN"}
                    </span>
                  )}
                </div>
                <div
                  className="bp-node__subtitle"
                  title={subtitle}
                  style={{
                    height: SUBTITLE_STRIP_H,
                    padding: "2px 10px 0",
                    fontSize: 10,
                    lineHeight: "12px",
                    color: "#cbd5e1",
                    opacity: 0.85,
                    whiteSpace: "nowrap",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                  }}
                >
                  {subtitle}
                </div>
                <div
                  className="bp-node__capsule"
                  title={capsule}
                  style={{
                    height: CAPSULE_STRIP_H,
                    margin: "2px 8px 4px",
                    padding: "3px 8px",
                    boxSizing: "border-box",
                    borderRadius: 999,
                    background: "rgba(255,255,255,0.08)",
                    border: "1px solid rgba(255,255,255,0.12)",
                    fontSize: 11,
                    lineHeight: "14px",
                    fontFamily: "var(--mono, ui-monospace, monospace)",
                    textAlign: "center",
                    whiteSpace: "nowrap",
                    overflow: "hidden",
                    textOverflow: "ellipsis",
                  }}
                >
                  {capsule}
                </div>

                <div className="bp-node__body">
                  {!spec && <div className="bp-node__unknown">Unknown kind “{node.kind}”</div>}
                  <div className="bp-node__cols">
                    <div className="bp-node__inputs">
                      {hasSliderBody(node) && renderSliderBody(node)}
                      {(spec?.inputs ?? []).map((pin) => {
                        const connected = pinConnected(connectedInputsByNodeId, node.id, pin.id);
                        const showControl = hasInlineControl(node, pin, connected);
                        return (
                          <div
                            key={pin.id}
                            className="bp-row"
                            style={{ height: inputRowHeight(node, pin, connected) }}
                          >
                            <div className="bp-rowline">
                              {renderPin(node, pin, "Input")}
                              <span className="bp-pin-label" title={`${pin.name} (${pin.pin_type})`}>
                                {pin.name}
                              </span>
                            </div>
                            {showControl && renderControl(node, pin)}
                          </div>
                        );
                      })}
                    </div>
                    <div className="bp-node__outputs">
                      {(spec?.outputs ?? []).map((pin) => (
                        <div key={pin.id} className="bp-rowline bp-rowline--out">
                          <span className="bp-pin-label bp-pin-label--out" title={`${pin.name} (${pin.pin_type})`}>
                            {pin.name}
                          </span>
                          {renderPin(node, pin, "Output")}
                        </div>
                      ))}
                    </div>
                  </div>
                </div>
              </div>
            );
          })}

          {graph.nodes.length === 0 && (
            <div className="bp-empty">
              <strong>Empty blueprint</strong>
              <span>Double-click or right-click the canvas, or press “+ Add Node”. To connect nodes, drag from a coloured output pin to an input pin to wire it.</span>
            </div>
          )}
        </div>

        {/* ---------- Context menu ---------- */}
        {menu && (!menu.node || menu.node === nodeById.get(menu.node.id)) && (
          <div
            className="bp-menu"
            style={{
              left: menu.x,
              top: menu.y,
              maxWidth: "calc(100% - 24px)",
              maxHeight: `min(${MENU_MAX_HEIGHT}px, calc(100% - 24px))`,
            }}
            onPointerDown={(e) => e.stopPropagation()}
            onPointerDownCapture={() => { menuOrigin.current = null; }}
            onKeyDownCapture={(e) => {
              menuOrigin.current = null;
              // Keep native Tab and button activation, but don't let the
              // viewport also repeat a command or delete a selected object.
              e.stopPropagation();
              if (e.nativeEvent.isComposing || e.nativeEvent.keyCode === 229) return;
              if (e.key === "Escape") {
                e.preventDefault();
                setMenu(null);
                return;
              }
              if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
              if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
              const search = e.currentTarget.querySelector<HTMLInputElement>(".bp-menu__search input");
              const items = Array.from(e.currentTarget.querySelectorAll<HTMLButtonElement>(".bp-menu__item"));
              const index = items.findIndex(item => item === e.target);
              if (!items.length || (index < 0 && e.target !== search)) return;
              e.preventDefault();
              const next = e.key === "ArrowDown" ? items[index + 1] :
                index < 0 ? items[items.length - 1] : items[index - 1];
              (next ?? search)?.focus();
              next?.scrollIntoView({ block: "center" });
            }}
            onInputCapture={() => { menuOrigin.current = null; }}
            onPointerMove={(e) => {
              const origin = menuOrigin.current;
              if (origin && !atMenuOrigin(origin, e)) {
                menuOrigin.current = null;
              }
            }}
          >
            {menu.node ? (
              <div role="group" aria-label={menu.node.label || menu.node.kind} style={{ overflowY: "auto" }}>
                <div className="bp-menu__search">{menu.node.label || menu.node.kind}</div>
                <button type="button" className="bp-menu__item" autoFocus
                  onClick={() => { setSelected(menu.node!.id); setMenu(null); }}>
                  {language === "zh-CN" ? "仅选此节点" : "Select only this node"}
                </button>
                {!menu.node.kind.startsWith("event.") && (
                  <button type="button" className="bp-menu__item"
                    onClick={() => { duplicateNode(menu.node!.id); setMenu(null); }}>
                    {language === "zh-CN" ? "复制此节点" : "Duplicate this node"}
                  </button>
                )}
                <button type="button" className="bp-menu__item"
                  onClick={() => { fitView(); setMenu(null); }}>
                  {language === "zh-CN" ? "缩放至全部节点" : "Fit all nodes"}
                </button>
              </div>
            ) : <>
            <div className="bp-menu__search">
              <Search size={14} />
              <input
                autoFocus
                value={menuSearch}
                onChange={(e) => setMenuSearch(e.target.value)}
                placeholder="Search actions…"
                aria-label="Search nodes"
              />
              <button type="button" className="bp-menu__close" onClick={() => setMenu(null)} aria-label="Close menu">
                <X size={14} />
              </button>
            </div>
            <div
              className="bp-menu__chips"
              role="group"
              aria-label="Filter nodes by category"
              style={{
                display: "flex",
                flexWrap: "nowrap",
                flexShrink: 0,
                gap: 6,
                padding: "8px 9px",
                // Reserve the margins, search field and at least one result
                // below its group header. Keep the category strip scrollable.
                maxHeight: Math.max(38, containerSize.height - 126),
                overflowY: "auto",
                overflowX: "auto",
                background: "var(--bg-1)",
                borderBottom: "1px solid var(--line)",
              }}
            >
              <button
                type="button"
                className={`bp-menu__chip${menuCategory === "All" ? " is-active" : ""}`}
                aria-pressed={menuCategory === "All"}
                onClick={() => setMenuCategory("All")}
                title="Show all categories"
                style={{
                  display: "inline-flex",
                  alignItems: "center",
                  gap: 5,
                  flexShrink: 0,
                  whiteSpace: "nowrap",
                  padding: "3px 8px",
                  borderRadius: 999,
                  border:
                    menuCategory === "All"
                      ? "1px solid var(--accent-solid)"
                      : "1px solid var(--line)",
                  background:
                    menuCategory === "All" ? "var(--accent-solid)" : "transparent",
                  color: menuCategory === "All" ? "#fff" : "var(--text-1)",
                  fontSize: 11,
                  fontWeight: 600,
                  cursor: "pointer",
                }}
              >
                All
                <span style={{ fontFamily: "var(--mono)", fontSize: 9, opacity: 0.75 }}>
                  {menuMatchTotal}
                </span>
              </button>
              {CATEGORY_ORDER.map((cat) => {
                const count = menuCategoryCounts.get(cat) ?? 0;
                const isActive = menuCategory === cat;
                return (
                  <button
                    key={cat}
                    type="button"
                    className={`bp-menu__chip${isActive ? " is-active" : ""}`}
                    aria-pressed={isActive}
                    onClick={() => setMenuCategory(cat)}
                    title={`Show only ${cat} nodes`}
                    style={{
                      display: "inline-flex",
                      alignItems: "center",
                      gap: 5,
                      flexShrink: 0,
                      whiteSpace: "nowrap",
                      padding: "3px 8px",
                      borderRadius: 999,
                      border: isActive
                        ? `1px solid ${CATEGORY_COLORS[cat]}`
                        : "1px solid var(--line)",
                      background: isActive ? CATEGORY_COLORS[cat] : "transparent",
                      color: isActive ? "#fff" : "var(--text-1)",
                      fontSize: 11,
                      fontWeight: 600,
                      cursor: "pointer",
                      opacity: count === 0 && !isActive ? 0.45 : 1,
                    }}
                  >
                    <span
                      aria-hidden="true"
                      style={{
                        width: 7,
                        height: 7,
                        borderRadius: 999,
                        background: CATEGORY_COLORS[cat],
                        flexShrink: 0,
                      }}
                    />
                    {cat}
                    <span style={{ fontFamily: "var(--mono)", fontSize: 9, opacity: 0.75 }}>
                      {count}
                    </span>
                  </button>
                );
              })}
            </div>
            <div
              className="bp-menu__list"
              style={{ maxHeight: "min(360px, 55vh)", overflowY: "auto" }}
            >
              {catalog.length === 0 && <div className="bp-menu__empty">Loading node catalog…</div>}
              {catalog.length > 0 && menuGroups.length === 0 && (
                <div className="bp-menu__empty">
                  No nodes match{menuSearch.trim() ? <> “{menuSearch}”</> : null}
                  {menuCategory !== "All" ? <> in {menuCategory}</> : null}
                </div>
              )}
              {menuGroups.map((group) => (
                <div key={group.cat ?? "exact"} className="bp-menu__group">
                  <div className="bp-menu__group-title" style={{
                    background: group.cat ? CATEGORY_GRADIENTS[group.cat] : "var(--bg-2)",
                  }}>
                    {group.cat ?? (language === "zh-CN" ? "精确匹配" : "Exact matches")}
                  </div>
                  {group.specs.map((spec) => (
                    <button
                      key={spec.kind}
                      type="button"
                      className="bp-menu__item"
                      onClick={() => spawnNode(spec, menu.wx, menu.wy)}
                      title={spec.kind === "curve.offset_normal" ? semanticSubtitle(spec, spec, language) : spec.description}
                    >
                      <span className="bp-menu__item-title">{/[一-龥]/.test(menuSearch) ? menuIndex.title(spec) : offsetMenuTitle(spec, language)}</span>
                      <span className="bp-menu__item-kind">{spec.kind}</span>
                      {spec.is_pure && <span className="bp-menu__item-pure">pure</span>}
                    </button>
                  ))}
                </div>
              ))}
            </div>
            </>}
          </div>
        )}

        {/* Q-23B: wire hover tooltip pill (source/target pins + type badge) */}
        {hoverWireInfo && (
          <div
            className="bp-wire-tooltip"
            role="tooltip"
            style={{
              position: "absolute",
              top: 10,
              left: "50%",
              transform: "translateX(-50%)",
              zIndex: 30,
              pointerEvents: "none",
              display: "flex",
              alignItems: "center",
              gap: 8,
              maxWidth: "min(720px, calc(100% - 24px))",
              padding: "5px 12px",
              borderRadius: 999,
              background: "rgba(13,17,23,0.92)",
              border: "1px solid rgba(255,255,255,0.18)",
              color: "#e2e8f0",
              fontSize: 12,
              whiteSpace: "nowrap",
              overflow: "hidden",
              textOverflow: "ellipsis",
            }}
          >
            <span style={{ overflow: "hidden", textOverflow: "ellipsis" }}>{hoverWireInfo.text}</span>
            <span
              style={{
                flexShrink: 0,
                padding: "1px 7px",
                borderRadius: 999,
                fontSize: 10,
                fontWeight: 700,
                color: "#0b0f14",
                background: PIN_COLORS[hoverWireInfo.pinType],
              }}
            >
              {hoverWireInfo.typeBadge}
            </span>
          </div>
        )}

        {/* Q-23B: interactive minimap, bottom-right (click/drag pans) */}
        {showMinimap && graph.nodes.length > 0 && (
          <div
            className="bp-minimap"
            data-bp-minimap="1"
            title="Minimap — click or drag to pan"
            style={{
              position: "absolute",
              right: 12,
              bottom: 52,
              width: MINIMAP_W,
              height: MINIMAP_H,
              zIndex: 25,
              borderRadius: 8,
              background: "rgba(13,17,23,0.88)",
              border: "1px solid rgba(255,255,255,0.18)",
              overflow: "hidden",
              touchAction: "none",
              cursor: "grab",
            }}
            onPointerDown={(e) => {
              e.stopPropagation();
              if (e.button !== 0) return;
              e.currentTarget.setPointerCapture(e.pointerId);
              setMinimapDragging(true);
              panFromMinimapPointer(e.clientX, e.clientY, e.currentTarget);
            }}
            onPointerMove={(e) => {
              if (minimapDragging) panFromMinimapPointer(e.clientX, e.clientY, e.currentTarget);
            }}
            onPointerUp={(e) => {
              setMinimapDragging(false);
              try {
                e.currentTarget.releasePointerCapture(e.pointerId);
              } catch {
                /* pointer already released */
              }
            }}
            onPointerCancel={() => setMinimapDragging(false)}
          >
            <svg width={MINIMAP_W} height={MINIMAP_H} style={{ display: "block", pointerEvents: "none" }}>
              {graph.nodes.map((n) => {
                const p = worldToMinimapPoint({ x: n.position[0], y: n.position[1] }, minimapTransform);
                const h = minimapHeightForNode(n) * minimapTransform.scale;
                const fill = dataFlowHighlight.active
                  ? dataFlowHighlight.nodeIds.has(n.id)
                    ? "#38bdf8"
                    : "#475569"
                  : n.id === selectedNodeId
                    ? "#f8fafc"
                    : "#94a3b8";
                return (
                  <rect
                    key={n.id}
                    x={p.x}
                    y={p.y}
                    width={Math.max(2, NODE_WIDTH * minimapTransform.scale)}
                    height={Math.max(2, h)}
                    rx={1.5}
                    fill={fill}
                    opacity={0.9}
                  />
                );
              })}
              <rect
                x={minimapViewport.x}
                y={minimapViewport.y}
                width={Math.max(4, minimapViewport.width)}
                height={Math.max(4, minimapViewport.height)}
                fill="none"
                stroke="#f0c438"
                strokeWidth={1.25}
              />
            </svg>
          </div>
        )}

        {/* ---------- Overlay chips ---------- */}
        <div className="bp-footer">
          <div
            className="bp-overlay bp-overlay--bl"
            title={`${graph.nodes.length} nodes · ${graph.wires.length} wires · Del: remove · Click wire: cut`}
          >
            <span className="bp-overlay__stats">{graph.nodes.length} nodes · {graph.wires.length} wires{commentGroups.length > 0 ? ` · ${commentGroups.length} comment box(es)` : ""}</span>
            {ghImportNote && (
              <span
                className="bp-overlay__gh"
                title={ghImportNote}
                aria-live="polite"
                style={{
                  color: "#fbbf24",
                  maxWidth: 560,
                  whiteSpace: "normal",
                  overflowWrap: "anywhere",
                  lineHeight: 1.35,
                  fontWeight: 600,
                }}
              >
                {ghImportNote}
              </span>
            )}
            {selectedIds.length > 1 ? (
              <span className="bp-overlay__sel">{selectedIds.length} selected</span>
            ) : selectedNodeId && (
              <span className="bp-overlay__sel">
                {nodeById.get(selectedNodeId)?.kind ?? selectedNodeId}
              </span>
            )}
            <span className="bp-overlay__dim">Shift+click: multi-select · Ctrl+G: comment box · F: fit · Del: remove · Click wire: cut</span>
          </div>

          <div className="bp-overlay bp-overlay--br">
            <button
              type="button"
              className="bp-zoom-btn"
              onClick={() =>
                commitViewport(panRef.current, Math.max(0.10, zoomRef.current * 0.85))
              }
              aria-label="Zoom out"
            >
              <Minus size={13} />
            </button>
            <button
              type="button"
              className="bp-zoom-btn bp-zoom-btn--label"
              onClick={fitView}
              title="Fit whole graph in view (F)"
            >
              <Maximize size={12} /> {Math.round(zoom * 100)}%
            </button>
            <button
              type="button"
              className="bp-zoom-btn"
              onClick={() =>
                commitViewport(panRef.current, Math.min(2.6, zoomRef.current * 1.18))
              }
              aria-label="Zoom in"
            >
              <ZoomIn size={13} />
            </button>
            <button
              type="button"
              className="bp-zoom-btn bp-zoom-btn--fit"
              onClick={fitView}
              title="Fit whole graph in view"
              aria-label="Fit whole graph in view"
            >
              <Maximize size={12} /> Fit
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
