import {overviewPanDecision,type OverviewPanCoverage} from "../core/blueprint/overviewPanCoverage";
import {BlueprintViewportIndex} from "../core/blueprint/blueprintViewportIndex";
import {BlueprintPublicParameterPanel} from "./BlueprintPublicParameterPanel";
import {remapBlueprintParameterFormulas,describeBlueprintParameters} from "../api/bridge";
import {reconcilePublicParameters,applyClonedParameterFormulas,hasAuthoredParameterFormulas,snapshotFormulaValues,describeParameterSurface,displayNumber,storageNumber,sliderDomain,type ParameterDescriptor} from "../core/blueprint/parameterSurface";
import {massPropertiesPresentation} from "../core/blueprint/massPropertiesReport";
import {currentMassPropertiesReports} from "../core/blueprint/massPropertiesReportPresentation";
import { viewportInteractionProfile } from "../rhino/interactionPreference";
import { isCommandImeKey } from "../rhino/commandPhysicalKeys";
import { GrasshopperRibbon } from "./GrasshopperRibbon";
import { BlueprintHelpOverlay, blueprintHelpTrigger } from "./BlueprintHelpOverlay";
import { roofCurveMode, roofCurveModeChoices, roofCurveModeLabel } from "../core/blueprint/roofCurveModes";
import { blueprintVisibleInputs } from "../core/blueprint/blueprintVisibleInputs";
import { nativeTypedPortsCompatible } from "../core/blueprint/nativeTypedPorts";
import { isNativeCurveCollectionKind, isNativeCurveTransformKind, supportedBlueprintVisualPorts } from "../core/blueprint/blueprintVisualPorts";
import { blueprintPinLabel, blueprintPinTypeLabel } from "../core/blueprint/blueprintComponentHelp";
import { stopViewportToolKeys } from "./stopViewportToolKeys";
import { BlueprintBoolListInput, BlueprintFloatListInput } from "./BlueprintFloatListInput";
import type { ExactBlueprintBakeSelectionV2 } from "../core/blueprint/exactBlueprintBakeV2";
import { blueprintLiteralEditor, formatBlueprintLiteralNumber, parseBlueprintLiteralNumber } from "../core/blueprint/literalDraft";
import { canInsertGuardrailExample,createGuardrailExample } from "../core/blueprint/guardrailExample";
import { nodeDiagnostics } from "../core/blueprint/nodeDiagnostics";
import {currentPhysicsReports,physicsReportPresentation} from "../core/blueprint/physicsReportPresentation";
import { isLengthField, parseLengthDraft } from "../core/blueprint/lengthDraft";
import { isEmptyCurveSlot } from "../core/blueprint/fillCurveSlot";
import { connectSingleInput } from "../core/blueprint/connectSingleInput";
import { duplicateBlueprintEditorSelection, duplicateBlueprintSelection } from "../core/blueprint/duplicateBlueprintSelection";
import { addBlueprintClusterMembers,expandBlueprintClusterSelection,
  packBlueprintCluster,positionBlueprintClusterProjection,projectBlueprintClusters,pruneBlueprintClusters,
  resolveBlueprintClusterPort,unpackBlueprintCluster } from "../core/blueprint/blueprintClusters";
import { serializeStandaloneBlueprint } from "../core/blueprint/standaloneBlueprintFile";
const graphSessionIds = new WeakMap<object, number>();
let nextGraphSessionId = 1;
const sessionToken = (obj: object): number => {
  let id = graphSessionIds.get(obj);
  if (id === undefined) { id = nextGraphSessionId++; graphSessionIds.set(obj, id); }
  return id;
};
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState,type MutableRefObject } from "react";
import type {BlueprintMoveHistoryV2,BlueprintMoveModeV2} from "../app/useBlueprintPreviewMoveV2";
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
  PinDirection,
  PinValue,
  Wire,
} from "../types/blueprint";
import { t } from "../i18n";
/* Q-23B: human-readability helpers (bilingual titles, capsule, data-flow,
   wire tooltips, DAG layout, minimap geometry). Pure TS, no DOM cost. */
import { buildNodeMenuSearch } from "../core/blueprint/nodeMenuSearch";
import { buildBlueprintNodeGroupLabels, locateBlueprintNodes } from "../core/blueprint/locateBlueprintNodes";
import {
  createBlueprintEditorHistory, pushEditorSnapshot, stepEditorHistory, removeDeletedGroupMembers,
  type BlueprintEditorHistory, type BlueprintCommentGroup,
} from "../core/blueprint/documentHistory";
import {
  CAPSULE_STRIP_H,
  READABILITY_STRIP_H,
  SUBTITLE_STRIP_H,
  blueprintCategoryLabel,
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
  nodeWorldRect,
  wireWorldRect,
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
  Interval: "#e0a558",
  Curve: "#3dc1f5",
  Geometry: "#ff8c38",
  Brep: "#e97936",
  BrepList: "#ffb078",
  NurbsCurve: "#52b9c9",
  NurbsSurface: "#d99d70",
  FloatList: "#b388ff",
  BoolList: "#77d59e",
  CurveList: "#b388ff",
  GeometryList: "#b388ff",
  Vec3List: "#b388ff",
  FloatTree: "#b388ff",
  BoolTree: "#77d59e",
  Vec3Tree: "#b388ff",
  PhysicsGoals: "#f2a56d",
  EdgeRefs: "#53c1d3", FaceRefs: "#e9ac35", VertexRefs: "#a4ceef",
};

// Payload styling only. List-valued inputs still take a single incoming wire.
const LIST_TYPES: PinType[] = ["FloatList", "BoolList", "CurveList", "GeometryList", "Vec3List", "BrepList"];

/* ------------------------------------------------------------------ */
/* P-3.5B: Grasshopper ribbon + quick search + preview helpers          */
/* ------------------------------------------------------------------ */

const PREVIEW_PIN_TYPES: PinType[] = ["Geometry", "GeometryList", "Curve", "CurveList"];

/** P-3.5B: nodes whose output can preview in the 3D viewport. */
function supportsViewportPreview(spec: NodeSpec | undefined): boolean {
  if (!spec) return false;
  if (supportedBlueprintVisualPorts(spec.kind).length) return true;
  if (spec.kind.startsWith("event.") || spec.kind.startsWith("output.")) return false;
  return spec.outputs.some((p) => PREVIEW_PIN_TYPES.includes(p.pin_type));
}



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

export {
  BLUEPRINT_HISTORY_LIMIT, createBlueprintHistory, cloneBlueprintGraph, pushBlueprintSnapshot,
  undoBlueprintSnapshot, redoBlueprintSnapshot,
} from "../core/blueprint/documentHistory";
export type { BlueprintHistoryState, BlueprintCommentGroup } from "../core/blueprint/documentHistory";

export function duplicateBlueprintNode(
  graph: BlueprintGraph,
  nodeId: string,
  newNodeId: string = uid("node"),
): { graph: BlueprintGraph; nodeId: string | null } {
  const result = duplicateBlueprintSelection(graph, [nodeId], (kind) => kind === "node" ? newNodeId : uid(kind));
  return { graph: result.graph, nodeId: result.copies.get(nodeId) ?? null };
}

/* ------------------------------------------------------------------ */
/* Q-14B: UE comment groups, multi-node align + fit transforms (pure)  */
/* ------------------------------------------------------------------ */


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
 * an optional explicit minimum and maximum. By default Fit can frame a
 * graph of any finite extent, rather than clipping large authored graphs.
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
  const minZoom = options?.minZoom ?? 0;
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
  if (!Number.isFinite(zoom) || zoom <= 0) return fallback;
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

function intervalInput(node: NodeInstance, pin: PinDef) {
  const value = node.params[pin.id] ?? pin.default_value;
  return value?.kind === "Interval" ? value.value : undefined;
}

function inputRowHeight(node: NodeInstance, pin: PinDef, connected: boolean): number {
  if (connected || node.kind.startsWith("editor.cluster:")) return ROW_LINE_H;
  switch (pin.pin_type) {
    case "Float":
    case "Int":
      /* pin row + field/drag-bar row */
      return ROW_LINE_H + 32;
    case "String":
      return 50;
    case "Interval":
      return ROW_LINE_H + (intervalInput(node, pin) ? 2 * AXIS_ROW_H + 10 : 0);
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
  if (connected || node.kind.startsWith("editor.cluster:")) return false;
  return pin.pin_type === "Interval" ? !!intervalInput(node, pin)
    : ["Float", "Int", "Bool", "String", "Vec3"].includes(pin.pin_type);
}

function nodeHeight(
  spec: NodeSpec | undefined,
  node: NodeInstance,
  connectedInputsByNodeId?: ReadonlyMap<string, ReadonlySet<string>>,
): number {
  /* Q-23B: subtitle + parameter-capsule strip sits between header and body. */
  if (!spec) return HEADER_H + READABILITY_STRIP_H + BODY_PAD_TOP + 44 + BODY_PAD_TOP;
  const inputSum = blueprintVisibleInputs(spec.inputs, node, connectedInputsByNodeId?.get(node.id)).reduce(
    (s, p) => s + inputRowHeight(node, p, pinConnected(connectedInputsByNodeId, node.id, p.id)),
    0,
  );
  const editorExtra = hasSliderBody(node) ? SLIDER_BODY_H : blueprintLiteralEditor(node.kind)?.height ?? 0;
  const outputSum = spec.outputs.length * ROW_LINE_H;
  return HEADER_H + READABILITY_STRIP_H + BODY_PAD_TOP + Math.max(inputSum + editorExtra, outputSum, 26) + BODY_PAD_TOP;
}

function inputAnchor(
  spec: NodeSpec | undefined,
  node: NodeInstance,
  pinId: string,
  connectedInputsByNodeId?: ReadonlyMap<string, ReadonlySet<string>>,
): { x: number; y: number } {
  let y = node.position[1] + HEADER_H + READABILITY_STRIP_H + BODY_PAD_TOP + 11;
  if (spec) {
    for (const p of blueprintVisibleInputs(spec.inputs, node, connectedInputsByNodeId?.get(node.id))) {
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
    for (const p of blueprintVisibleInputs(spec.inputs, node, connectedInputsByNodeId?.get(node.id))) {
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
  // Avoid a dense subpixel grid obscuring the real graph in overview.
  const minor = Math.max(8, 24 * zoom);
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

/** Match native transform numeric and vector-list inputs without
 * changing the compatibility of generic pins. */
export function pinsCompatibleForWire(a: WirePinEndpoint, b: WirePinEndpoint): boolean {
  if (pinsCompatible(a.pinType, b.pinType)) return true;
  if (nativeTypedPortsCompatible(a,b) || nativeTypedPortsCompatible(b,a)) return true;
  const topologyBody = (input:WirePinEndpoint,source:WirePinEndpoint) =>
    input.pinType === "Geometry" && input.pinId === "geometry" && source.pinType === "Brep" &&
    (input.nodeKind === "brep.deconstruct_topology" || input.nodeKind === "solid.fillet_edges_exact" ||
     input.nodeKind === "solid.chamfer_edges_exact" || input.nodeKind === "solid.shell_openings_exact");
  if(topologyBody(a,b) || topologyBody(b,a)) return true;
  const cullItem = (input: WirePinEndpoint, source: WirePinEndpoint) =>
    input.nodeKind === "list.cull_bool_points" && (
      (input.pinId === "pattern" && input.pinType === "BoolList" && source.pinType === "Bool") ||
      (input.pinId === "points" && input.pinType === "Vec3List" && source.pinType === "Vec3")
    );
  if (cullItem(a, b) || cullItem(b, a)) return true;
  const vectorDisplayItem = (input: WirePinEndpoint, source: WirePinEndpoint) =>
    input.nodeKind === "vector.display" && (input.pinId === "base" || input.pinId === "vector") &&
    input.pinType === "Vec3List" && source.pinType === "Vec3";
  if (vectorDisplayItem(a, b) || vectorDisplayItem(b, a)) return true;
  const scaleFactor = (input: WirePinEndpoint, source: WirePinEndpoint) =>
    input.nodeKind === "transform.scale" && input.pinId === "factor" && input.pinType === "Vec3" &&
    (source.pinType === "Float" || source.pinType === "Int" || source.pinType === "FloatList");
  if (scaleFactor(a, b) || scaleFactor(b, a)) return true;
  const item = a.pinType === "Vec3List" ? b : b.pinType === "Vec3List" ? a : undefined;
  if (item?.pinType === "Vec3") {
    const { nodeKind, pinId } = item;
    if (
      (nodeKind === "transform.move" && pinId === "offset") ||
      (nodeKind === "transform.rotate_axis" && (pinId === "origin" || pinId === "axis")) ||
      (nodeKind === "transform.scale" && (pinId === "center" || pinId === "factor")) ||
      ((nodeKind === "transform.rotate_z" || nodeKind === "transform.scale_xyz") && pinId === "center")
    ) return true;
  }
  const curveTransform = (geometry:WirePinEndpoint,curve:WirePinEndpoint) => {
    if(geometry.pinType!=="Geometry"||geometry.pinId!=="geometry"||
      !isNativeCurveTransformKind(geometry.nodeKind))return false;
    if(curve.pinType==="Curve")return true;
    if(curve.pinType!=="CurveList")return false;
    // Only known native collectors and CurveList consumers support
    // ordered native curve groups carried by a Geometry transform socket.
    return (isNativeCurveCollectionKind(curve.nodeKind)&&["curves","list_a","list_b"].includes(curve.pinId))||
      (curve.nodeKind==="curve.join_native"&&curve.pinId==="curves")||
      (curve.nodeKind==="nurbs.loft"&&curve.pinId==="curves")||
      (curve.nodeKind==="nurbs.planar_trimmed"&&curve.pinId==="holes")||
      (curve.nodeKind==="nurbs.sweep2"&&curve.pinId==="profiles");
  };
  return curveTransform(a,b)||curveTransform(b,a);
}

/** Resolve both visible pin claims to the same authoritative endpoints used by
 * pointer hover and commit. Legacy unknown nodes remain readable, not forged
 * wire targets; existing canonical graph/wires are left intact. */
export interface BlueprintWireGestureEndpoint {
  nodeId:string; pinId:string; pinType:PinType; direction:PinDirection;
}
export function resolveCompatibleBlueprintWire(graph:BlueprintGraph, specs:ReadonlyMap<string,NodeSpec>,
    a:BlueprintWireGestureEndpoint,b:BlueprintWireGestureEndpoint) {
  if(a.direction===b.direction)return null;
  const resolve=(p:BlueprintWireGestureEndpoint)=>{
    const actual=resolveBlueprintClusterPort(graph,p.nodeId,p.pinId,p.direction);
    if(!actual)return null;
    const cluster=graph.clusters?.find(c=>c.id===p.nodeId);
    if(cluster&&!cluster.ports.some(port=>port.id===p.pinId&&port.direction===p.direction&&port.pinType===p.pinType))return null;
    const node=graph.nodes.find(n=>n.id===actual.nodeId);
    if(!node)return null;
    const spec=specs.get(node.kind);
    const pin=(p.direction==="Input"?spec?.inputs:spec?.outputs)?.find(x=>x.id===actual.pinId);
    if(!pin||pin.pin_type!==p.pinType)return null;
    return {...actual,pinType:pin.pin_type,nodeKind:node.kind};
  };
  const from=resolve(a.direction==="Output"?a:b),to=resolve(a.direction==="Input"?a:b);
  if(!from||!to||(from.nodeId===to.nodeId&&from.pinId===to.pinId)||!pinsCompatibleForWire(from,to))return null;
  return {from,to};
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
  literal?: boolean;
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
export function NumericDraftInput({
  lengthNotice,
  value,
  isInt = false,
  literal = false,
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

  const format = (n: number) => literal ? formatBlueprintLiteralNumber(n) : formatNumber(n, isInt);
  const normalize = (raw: string): number | null => {
    if (literal) return parseBlueprintLiteralNumber(raw, isInt);
    const parsed = parseNumericDraft(raw);
    if (parsed === null) return null;
    return isInt ? Math.round(parsed) : parsed;
  };

  const commitDraft = (raw: string) => {
    const next = normalize(raw);
    if (next !== null && !Object.is(next, valueRef.current)) onCommit(next);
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
      inputMode={literal || lengthNotice ? "text" : "decimal"}
      autoComplete="off"
      spellCheck={false}
      value={draft ?? format(value)}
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
        if (!lengthNotice && !literal) commitDraft(raw);
      }}
      onKeyDown={(e) => {
        // Never let Delete/Backspace/Enter/arrows reach the canvas shortcuts.
        e.stopPropagation();
        if (literal && isCommandImeKey(e.nativeEvent)) return;
        if ((lengthNotice || literal) && (e.key === "Enter" || e.key === "Escape")) {
          // Blur commits the whole draft, including Enter. Never publish
          // partial literal notation or a length before its suffix.
          e.preventDefault();
          discardRef.current = e.key === "Escape";
          e.currentTarget.blur();
          return;
        }
        if (e.key === "Enter") {
          e.preventDefault();
          e.currentTarget.blur();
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
          } else if (literal) {
            const base = normalize(e.currentTarget.value);
            if (base !== null) {
              const next = format(base + change);
              if (normalize(next) !== null) setDraft(next);
            }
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
          e.currentTarget.value = format(valueRef.current);
          return;
        }
        if (draft === null) return;
        const el = e.currentTarget;
        // Ordinary typing already publishes its unrounded value on change.
        // Only literals defer publication until confirmation.
        const next = literal ? commitDraft(el.value) : null;
        setDraft(null);
        el.value = format(next ?? valueRef.current);
      }}
      onPointerDown={(e) => e.stopPropagation()}
      onMouseDown={(e) => e.stopPropagation()}
      onClick={(e) => e.stopPropagation()}
      onDoubleClick={(e) => e.stopPropagation()}
    />
  );
}

/** Compact inline drag-bar shown next to every unconnected Float/Int field. */
type NumericScrubLifecycle = {
  onScrubStart: () => void;
  onScrubEnd: (commit: boolean) => void;
  onScrubHistory: (redo: boolean) => void;
};

function useNumericScrubPointer(
  value: number,
  resolver: () => (dx: number, e: React.PointerEvent<HTMLElement>) => number,
  onChange: (v: number) => void,
  { onScrubStart, onScrubEnd, onScrubHistory }: NumericScrubLifecycle,
) {
  const drag = useRef<{
    id: number; x: number; start: number; last: number; resolve: ReturnType<typeof resolver>;
  } | null>(null);
  const endRef = useRef(onScrubEnd);
  endRef.current = onScrubEnd;

  const finish = useCallback((commit: boolean, owner?: HTMLElement) => {
    const d = drag.current;
    if (!d) return;
    drag.current = null;
    document.body.classList.remove("bp-scrubbing");
    if (owner?.hasPointerCapture(d.id)) owner.releasePointerCapture(d.id);
    endRef.current(commit && d.last !== d.start);
  }, []);
  useEffect(() => () => finish(false), [finish]);

  const update = (next: number) => {
    const d = drag.current;
    if (d && next !== d.last) {
      d.last = next;
      onChange(next);
    }
  };

  return {
    drag, update,
    pointer: {
      onPointerDown: (e: React.PointerEvent<HTMLElement>) => {
        if (e.button !== 0 || drag.current) return;
        e.stopPropagation();
        e.preventDefault();
        e.currentTarget.focus();
        e.currentTarget.setPointerCapture(e.pointerId);
        drag.current = { id: e.pointerId, x: e.clientX, start: value, last: value, resolve: resolver() };
        onScrubStart();
        document.body.classList.add("bp-scrubbing");
      },
      onPointerMove: (e: React.PointerEvent<HTMLElement>) => {
        const d = drag.current;
        if (d?.id === e.pointerId) update(d.resolve(e.clientX - d.x, e));
      },
      onPointerUp: (e: React.PointerEvent<HTMLElement>) => {
        if (drag.current?.id === e.pointerId) finish(true, e.currentTarget);
      },
      onPointerCancel: (e: React.PointerEvent<HTMLElement>) => {
        if (drag.current?.id === e.pointerId) finish(false, e.currentTarget);
      },
      onLostPointerCapture: (e: React.PointerEvent<HTMLElement>) => {
        if (drag.current?.id === e.pointerId) finish(false);
      },
    },
    cancelKey: (e: React.KeyboardEvent<HTMLElement>) => {
      if (e.key !== "Escape" || !drag.current) return false;
      e.preventDefault();
      e.stopPropagation();
      finish(false, e.currentTarget);
      return true;
    },
    historyKey: (e: React.KeyboardEvent<HTMLElement>) => {
      const key = e.key.toLowerCase();
      if (drag.current || e.altKey || !(e.ctrlKey || e.metaKey) || (key !== "z" && key !== "y")) return false;
      e.preventDefault();
      e.stopPropagation();
      if (!e.repeat) onScrubHistory(key === "y" || e.shiftKey);
      return true;
    },
  };
}

function DragBar({
  language = "en", value,
  isInt = false,
  min,
  max,
  bounded = false,
  preferredStep,
  ariaLabel,
  onChange,
  onScrubStart,
  onScrubEnd,
  onScrubHistory,
  onReset,
}: NumericScrubLifecycle & {
  language?: "en" | "zh-CN";
  value: number;
  isInt?: boolean;
  min: number;
  max: number;
  /** True for real range sliders; false lets an inline field scrub past min/max. */
  bounded?: boolean;
  preferredStep?:number;
  ariaLabel?: string;
  onChange: (v: number) => void;
  onReset?: () => void;
}) {
  const rangeRef = useRef({ min, max });
  const resolve = (v: number, l: number, h: number) => {
    const limit = Math.max(Math.abs(l), Math.abs(h)) * 1e4;
    const clamped = bounded ? Math.min(h, Math.max(l, v)) : Math.min(limit, Math.max(-limit, v));
    return isInt?Math.round(clamped):preferredStep?clamped:Math.round(clamped * 1000) / 1000;
  };
  const stepFor = (span: number) => preferredStep??(isInt ? Math.max(1, Math.round(span / 120)) : span / 160);
  const scrub = useNumericScrubPointer(value, () => {
    const { min: lo, max: hi } = rangeRef.current;
    const step = stepFor(Math.max(1e-6, hi - lo));
    return (dx, e) => resolve(value + dx * step * (e.shiftKey ? 0.1 : e.altKey ? 10 : 1), lo, hi);
  }, onChange, { onScrubStart, onScrubEnd, onScrubHistory });
  // Freeze the value window under the pointer for the whole gesture.
  if (!scrub.drag.current) rangeRef.current = { min, max };
  const { min: lo, max: hi } = rangeRef.current;
  const span = Math.max(1e-6, hi - lo);
  const fraction = Math.min(1, Math.max(0, (value - lo) / span));

  return (
    <div
      className="bp-dragbar"
      role="slider"
      tabIndex={0}
      aria-label={ariaLabel}
      aria-valuemin={min}
      aria-valuemax={max}
      aria-valuenow={value}
      title={t(language, "bp.scrub")}
      {...scrub.pointer}
      onDoubleClick={(e) => {
        e.stopPropagation();
        onReset?.();
      }}
      onKeyDown={(e) => {
        if (scrub.cancelKey(e) || scrub.historyKey(e)) return;
        e.stopPropagation();
        const dir = e.key === "ArrowLeft" || e.key === "ArrowDown" ? -1
          : e.key === "ArrowRight" || e.key === "ArrowUp" ? 1 : 0;
        if (!dir) return;
        e.preventDefault();
        const next = resolve(value + dir * stepFor(span), lo, hi);
        if (scrub.drag.current) scrub.update(next);
        else if (next !== value) {
          onScrubStart();
          onChange(next);
          onScrubEnd(true);
        }
      }}
    >
      <span className="bp-dragbar__fill" style={{ width: `${fraction * 100}%` }} />
      <span className="bp-dragbar__thumb" style={{ left: `${fraction * 100}%` }} />
    </div>
  );
}

/** Coloured X / Y / Z label that scrubs its coordinate on horizontal drag. */
function AxisScrubLabel({
  language = "en", axis, value, onChange, onScrubStart, onScrubEnd, onScrubHistory,
}: NumericScrubLifecycle & {
  language?: "en" | "zh-CN";
  axis: "x" | "y" | "z";
  value: number;
  onChange: (v: number) => void;
}) {
  const scrub = useNumericScrubPointer(value, () => (dx, e) => {
    const step = e.shiftKey ? 0.01 : e.altKey ? 1 : 0.1;
    return Math.round((value + dx * step) * 1e4) / 1e4;
  }, onChange, { onScrubStart, onScrubEnd, onScrubHistory });
  return (
    <span
      className={`bp-vec-axis__label is-${axis}`}
      title={`${axis.toUpperCase()} — ${language === "zh-CN" ? "拖动调值" : "drag to scrub"} · Shift ×0.1 · Alt ×10`}
      tabIndex={-1}
      {...scrub.pointer}
      onKeyDown={(e) => { if (!scrub.cancelKey(e)) scrub.historyKey(e); }}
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
  onSelectedNodeChange?: (id: string | null, origin?: "mirror") => void;
  /* P-3.5B: bake the current Blueprint preview into editable 3D geometry. */
  onFillCurveSlot?: (slot: NodeInstance) => void;
  onBakeToScene?: (target: ExactBlueprintBakeSelectionV2) => void;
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
  previewMoveHistory?: MutableRefObject<BlueprintMoveHistoryV2|null>;
  previewMoveMode?: {value:BlueprintMoveModeV2;change(value:BlueprintMoveModeV2):void};
  /* Q-23B: a .gh/.ghx file was imported via the toolbar button or by
     dropping it on the canvas. When provided, the parent owns applying
     the result (graph + comment groups + immediate compile); otherwise
     the canvas applies it locally through onGraphChange/onCompile. */
  onImportGrasshopperFile?: (file: File) => Promise<boolean>;
}

type NodeDrag = {
  kind: "node";
  pointerId: number;
  startX: number;
  startY: number;
  dx: number;
  dy: number;
  positions: ReadonlyMap<string, NodeInstance["position"]>;
  session: object | undefined;
  before: BlueprintGraph;
  latest: BlueprintGraph;
};

type DragState =
  | { kind: "pan"; node?: NodeInstance; startX: number; startY: number; panX: number; panY: number; button: number; moved: boolean }
  | NodeDrag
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
  locate?: boolean;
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

  const [openClusterId,setOpenClusterId]=useState<string|null>(null);
  const [publicParametersOpen,setPublicParametersOpen]=useState(true);
  const [selectedProxyId,setSelectedProxyId]=useState<string|null>(null);
  const [clusterNotice,setClusterNotice]=useState<string|null>(null);
  const activeCluster=graph.clusters?.find(c=>c.id===openClusterId);
  useEffect(()=>{if(openClusterId&&!activeCluster)setOpenClusterId(null);},[openClusterId,activeCluster]);
  const projection=useMemo(()=>projectBlueprintClusters(graph,activeCluster?.id??null),[graph,activeCluster?.id]);
  const displayedGraph=useMemo(()=>({...graph,nodes:projection.nodes as NodeInstance[],wires:projection.wires as Wire[]}),
    [graph,projection]);
  const displayedGraphRef=useRef(displayedGraph);
  displayedGraphRef.current=displayedGraph;
  const proxyIdsRef=useRef(projection.proxyIds);
  proxyIdsRef.current=projection.proxyIds;
  const boundaryIdsRef=useRef(projection.boundaryIds);
  boundaryIdsRef.current=projection.boundaryIds;
  const activeClusterIdRef=useRef(activeCluster?.id??null);
  activeClusterIdRef.current=activeCluster?.id??null;
  const solverReports=useMemo(()=>currentPhysicsReports(result,graph),[result,graph]);
  const massReports=useMemo(()=>currentMassPropertiesReports(result,graph),[result,graph]);
  const previewedNodes = useMemo(() => new Set([
    ...(result?.exactBlueprint?.visuals?.map(({ node }) => node) ?? []),
    ...(result?.blueprintVisuals?.map(({ node }) => node) ?? []),
  ]), [result]);
  const rootRef = useRef<HTMLDivElement>(null);
  const containerRef = useRef<HTMLDivElement | null>(null);
  const worldRef = useRef<HTMLDivElement | null>(null);
  const [pan, setPan] = useState({ x: 42, y: 34 });
  const [zoom, setZoom] = useState(0.92);
  // Fit can lower the interactive zoom floor to frame the actual graph.
  const zoomFloorRef = useRef(0.10);
  /* Container size is measured before publishing the initial graph layers. */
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
  const menuRef = useRef<HTMLDivElement | null>(null);
  const closeMenu = useCallback(() => {
    // Unmounting the focused search field or button otherwise leaves focus
    // on the document body, where CAD (not Blueprint) owns the next edit key.
    if (menuRef.current?.contains(document.activeElement))
      containerRef.current?.focus({ preventScroll: true });
    menuOrigin.current = null;
    setMenu(null);
  }, []);
  const [menuSearch, setMenuSearch] = useState("");
  const [menuCategory, setMenuCategory] = useState<NodeCategory | "All">("All");
  /* P-3.5B: Grasshopper component ribbon. */

  const selectedNodeId = selectedProxyId && projection.proxyIds.has(selectedProxyId)
    ? selectedProxyId : props.selectedNodeId !== undefined ? props.selectedNodeId : internalSelected;
  useEffect(()=>{
    if(props.selectedNodeId && !proxyIdsRef.current.has(props.selectedNodeId))setSelectedProxyId(null);
  },[props.selectedNodeId]);
  /* P-3.5B: mirror selection changes upward. Internal gestures already
     report synchronously below; this effect covers externally-driven
     selectedNodeId prop changes (and keeps the two paths deduplicated). */
  const lastReportedSelectionRef = useRef<string | null>(selectedNodeId);
  useEffect(() => {
    if (lastReportedSelectionRef.current === selectedNodeId) return;
    lastReportedSelectionRef.current = selectedNodeId;
    props.onSelectedNodeChange?.(selectedNodeId&&proxyIdsRef.current.has(selectedNodeId)?null:selectedNodeId,"mirror");
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [selectedNodeId, props.onSelectedNodeChange]);
  const setSelected = useCallback(
    (id: string | null, ids = id ? [id] : []) => {
      if(id&&boundaryIdsRef.current.has(id))return;
      const proxy=!!id&&proxyIdsRef.current.has(id);
      setSelectedProxyId(proxy?id:null);
      setInternalSelected(proxy?null:id);
      setSelectedIds(ids);
      lastReportedSelectionRef.current = id;
      props.onSelectedNodeChange?.(proxy?null:id);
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
      const primary=next[next.length-1]??null;
      const proxy=!!primary&&proxyIdsRef.current.has(primary);
      setSelectedIds(next);setSelectedProxyId(proxy?primary:null);
      setInternalSelected(proxy?null:primary);
      lastReportedSelectionRef.current=primary;
      props.onSelectedNodeChange?.(proxy?null:primary);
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
  // Coverage belongs to the last committed React graph, never merely the
  // transform already applied imperatively to the DOM.
  const committedViewportRef=useRef<{pan:typeof pan;zoom:number;coverage?:OverviewPanCoverage}>({pan,zoom});
  const measuredViewportSizeRef=useRef(containerSize);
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

  /** Before hit tests or gesture completion, publish any live viewport not
   * already represented by the committed coverage (including deferred pan). */
  const flushPendingViewport=useCallback(()=>{
    const committed=committedViewportRef.current,live=panRef.current;
    if(wheelRafRef.current===null&&committed.zoom===zoomRef.current&&committed.pan.x===live.x&&committed.pan.y===live.y)return;
    cancelPendingViewportCommit();
    flushSync(()=>{setZoom(zoomRef.current);setPan(panRef.current);});
  },[cancelPendingViewportCommit]);
  /** Live viewport update: refs + DOM now, React state this frame. */
  const setViewportLive = useCallback(
    (nextPan: { x: number; y: number }, nextZoom: number) => {
      panRef.current = nextPan;
      zoomRef.current = nextZoom;
      applyViewportToDom(nextPan, nextZoom);
      if(dragRef.current?.kind==="pan"&&typeof requestAnimationFrame==="function"){
        const coverage=committedViewportRef.current.coverage,size=measuredViewportSizeRef.current;
        const sameSize=coverage&&Math.abs(coverage.size.width-size.width)<0.5&&Math.abs(coverage.size.height-size.height)<0.5;
        const decision=overviewPanDecision(sameSize?coverage:undefined,nextPan,nextZoom,VIEWPORT_OVERSCAN_PX);
        if(decision==="defer")return;
        if(decision==="flush"){flushPendingViewport();return;}
      }
      scheduleViewportCommit();
    },
    [applyViewportToDom, scheduleViewportCommit,flushPendingViewport],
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

  /* Keep culling in sync with resize and initially hidden workspaces. */
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const update = () => {
      const rect = el.getBoundingClientRect(),previous=measuredViewportSizeRef.current;
      measuredViewportSizeRef.current={width:rect.width,height:rect.height};
      if(Math.abs(previous.width-rect.width)>=0.5||Math.abs(previous.height-rect.height)>=0.5){
        // A resize can expose new area without another pointer event. Publish
        // its new size together with the latest live pan/zoom rather than
        // letting deferred coverage remain tied to the old viewport.
        const committed=committedViewportRef.current,live=panRef.current;
        if(committed.zoom!==zoomRef.current||committed.pan.x!==live.x||committed.pan.y!==live.y){
          cancelPendingViewportCommit();setZoom(zoomRef.current);setPan(live);
        }
      }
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
  }, [cancelPendingViewportCommit]);

  /* Drop a pending viewport commit on unmount. */
  useEffect(() => cancelPendingViewportCommit, [cancelPendingViewportCommit]);

  /* Undo/redo history: explicit edits and coalesced live updates. */
  const graphHistoryOwner = props.graphHistoryOwner;
  const documentDomain = graphHistoryOwner?.session;
  const historyDomainRef = useRef(documentDomain);
  const [history, setHistory] = useState<BlueprintEditorHistory>(() => createBlueprintEditorHistory());
  const historyRef = useRef(history);
  historyRef.current = history;
  const applyingHistoryRef = useRef(false);
  const lastGraphRef = useRef(graph);
  const lastHistoryPushAtRef = useRef(0);
  const numericScrub = useRef<{ before: BlueprintGraph; latest: BlueprintGraph } | null>(null);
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
    numericScrub.current = null;
    if (dragRef.current?.kind === "node") dragRef.current = null;
    applyingHistoryRef.current = false;
    const empty = createBlueprintEditorHistory();
    historyRef.current = empty;
    setHistory(empty);
    setOpenClusterId(null);setClusterNotice(null);pendingLocate.current=null;
    setSelected(null);
    if (menu?.locate) closeMenu();
  }, [documentDomain, graph, graphHistoryOwner, setSelected, menu?.locate, closeMenu]);

  const recordGraphEdit = useCallback((before: BlueprintGraph, after: BlueprintGraph) => {
    lastGraphRef.current = after;
    lastHistoryPushAtRef.current = Number.NEGATIVE_INFINITY;
    const groupsBefore = commentGroupsRef.current;
    setHistory((h) => pushEditorSnapshot(h, before, groupsBefore, "graph"));
  }, []);

  const commitGraphEdit = useCallback((before: BlueprintGraph, after: BlueprintGraph, groupsAfter?: BlueprintCommentGroup[]) => {
    if (after === before) return;
    const next=reconcilePublicParameters(before,pruneBlueprintClusters(after),catalog);
    if (ownsHistory()) recordGraphEdit(before, next);
    if (groupsAfter && groupsAfter !== commentGroupsRef.current) setCommentGroups(groupsAfter);
    onGraphChangeRef.current(next);
  }, [ownsHistory, recordGraphEdit, setCommentGroups,catalog]);

  const commitGroupEdit = useCallback((groupsAfter: BlueprintCommentGroup[]) => {
    const groupsBefore = commentGroupsRef.current;
    if (groupsAfter === groupsBefore) return;
    if (ownsHistory()) {
      const currentGraph = graphRef.current;
      setHistory(h => pushEditorSnapshot(h, currentGraph, groupsBefore, "groups"));
      lastHistoryPushAtRef.current = Number.NEGATIVE_INFINITY;
    }
    setCommentGroups(groupsAfter);
  }, [ownsHistory, setCommentGroups]);

  const ownsNodeDrag = useCallback((drag: NodeDrag) =>
    historyDomainRef.current === drag.session &&
    (!graphHistoryOwner || (graphHistoryOwner.session === drag.session && graphHistoryOwner.graph === drag.latest)),
  [graphHistoryOwner]);

  const finishNodeDrag = useCallback((commit: boolean) => {
    const drag = dragRef.current;
    if (drag?.kind !== "node") return;
    dragRef.current = null;
    if (drag.before === drag.latest || !ownsNodeDrag(drag)) return;
    if (commit) {
      recordGraphEdit(drag.before, drag.latest);
    } else {
      lastGraphRef.current = drag.before;
      onGraphChangeRef.current(drag.before);
    }
  }, [ownsNodeDrag, recordGraphEdit]);
  const finishNodeDragRef = useRef(finishNodeDrag);
  finishNodeDragRef.current = finishNodeDrag;

  const travelEditorHistory = useCallback((direction: "undo" | "redo") => {
    if (!ownsHistory()) return;
    const { history: nextHistory, state } = stepEditorHistory(
      historyRef.current, graphRef.current, commentGroupsRef.current, direction,
    );
    if (nextHistory === historyRef.current) return;
    lastHistoryPushAtRef.current = Number.NEGATIVE_INFINITY;
    setHistory(nextHistory);
    setCommentGroups(state.groups);
    if (state.graph) {
      applyingHistoryRef.current = true;
      lastGraphRef.current = state.graph;
      onGraphChangeRef.current(state.graph);
      setSelected(null);
    }
  }, [ownsHistory, setCommentGroups, setSelected]);
  const undoBlueprint = useCallback(() => travelEditorHistory("undo"), [travelEditorHistory]);
  const redoBlueprint = useCallback(() => travelEditorHistory("redo"), [travelEditorHistory]);

  const previewMoveHistory=props.previewMoveHistory;
  useLayoutEffect(()=>{
    if(!previewMoveHistory)return;
    const bridge:BlueprintMoveHistoryV2={
      commit(before,after){
        if(before===after||graphRef.current!==before||!ownsHistory())return false;
        flushSync(()=>commitGraphEdit(before,after));
        // Public-parameter reconciliation and graph migration may canonicalize the graph.
        lastGraphRef.current=graphHistoryOwner?.graph??after;
        return true;
      },
      travel(direction){
        if(!ownsHistory()||!(direction==="undo"?historyRef.current.past.length:historyRef.current.future.length))return false;
        flushSync(()=>travelEditorHistory(direction));
        return true;
      },
    };
    previewMoveHistory.current=bridge;
    return ()=>{if(previewMoveHistory.current===bridge)previewMoveHistory.current=null;};
  },[previewMoveHistory,ownsHistory,commitGraphEdit,travelEditorHistory,graphHistoryOwner]);

  const duplicateNodes = useCallback(
    (nodeId?: string) => {
      const g = graphRef.current;
      const selection = nodeId ? [nodeId] : effectiveSelectedIds();
      const formulaCopies=new Map<string,string>();
      const { graph: next, copiedIds } = duplicateBlueprintEditorSelection(g, selection, activeClusterIdRef.current, uid,formulaCopies);
      const primary=copiedIds[copiedIds.length-1];
      if(!primary)return;
      const publish=(completed:BlueprintGraph)=>{if(graphRef.current!==g){setClusterNotice("Graph changed; retry duplication.");return;}commitGraphEdit(g,completed);
      if(completed.clusters?.some(c=>c.id===primary)){
        setSelected(null);setSelectedProxyId(primary);setSelectedIds(copiedIds);
      }else setSelected(primary,copiedIds);};
      if(formulaCopies.size&&hasAuthoredParameterFormulas(g.parameterSurface)){void remapBlueprintParameterFormulas(g,formulaCopies).then(async reply=>{if(!reply.ok){setClusterNotice(reply.error);return;}try{const candidate=applyClonedParameterFormulas(next,formulaCopies,reply.formulas);const verified=await describeBlueprintParameters(candidate);if(!verified.ok){setClusterNotice(verified.error);return;}publish(snapshotFormulaValues(candidate,verified.parameters));}catch(error){setClusterNotice(String(error));}});return;}
      publish(next);
    },
    [commitGraphEdit, effectiveSelectedIds, setSelected],
  );

  /** Q-14B: wrap the effective selection in a UE comment-box frame. */
  const wrapSelectedInCommentGroup = useCallback((): BlueprintCommentGroup | null => {
    const g = graphRef.current;
    const ids = effectiveSelectedIds().filter(id=>!proxyIdsRef.current.has(id)&&!boundaryIdsRef.current.has(id));
    if (ids.length === 0) return null;
    const heights = new Map<string, number>(
      g.nodes.map((n) => [
        n.id,
        nodeHeight(specByKindRef.current.get(n.kind), n, connectedInputsRef.current),
      ]),
    );
    const group = createCommentGroupFromNodes(g.nodes, ids, `${t(language, "bp.group")} ${commentGroups.length + 1}`, {
      heights,
    });
    if (!group) return null;
    commitGroupEdit([...commentGroupsRef.current, group]);
    return group;
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [effectiveSelectedIds, commentGroups.length, language, commitGroupEdit]);

  /** Q-14B: align/distribute the effective selection in place. */
  const applyAlign = useCallback(
    (mode: BlueprintAlignMode) => {
      const ids = effectiveSelectedIds().filter(id=>!boundaryIdsRef.current.has(id));
      if (ids.length < 2) return;
      const g = graphRef.current;
      const display=displayedGraphRef.current;
      const nextNodes=alignNodesPositions(display.nodes,ids,mode);
      commitGraphEdit(g,positionBlueprintClusterProjection(g,new Map(nextNodes.filter(n=>ids.includes(n.id)).map(n=>[n.id,n.position]))));
    },
    [commitGraphEdit, effectiveSelectedIds],
  );

  /** Delete every node in the effective (multi-)selection. */
  const deleteSelectedNodes = useCallback(() => {
    const g = graphRef.current;
    const ids = new Set(expandBlueprintClusterSelection(g,effectiveSelectedIds()));
    if(ids.size===0)return;
    commitGraphEdit(g, {
      ...g,
      nodes: g.nodes.filter((n) => !ids.has(n.id)),
      wires: g.wires.filter((w) => !ids.has(w.from_node) && !ids.has(w.to_node)),
    }, removeDeletedGroupMembers(commentGroupsRef.current, ids));
    setSelected(null);
  }, [commitGraphEdit, effectiveSelectedIds, setSelected]);

  const packSelectedCluster=useCallback(()=>{
    if(activeClusterIdRef.current)return;
    const g=graphRef.current,id=uid("cluster");
    try{
      const next=packBlueprintCluster(g,effectiveSelectedIds(),catalog,id,`${language==="zh-CN"?"组件组":"Cluster"} ${(g.clusters?.length??0)+1}`);
      commitGraphEdit(g,next);setClusterNotice(null);setSelected(null);
    }catch(error){setClusterNotice(error instanceof Error?error.message:String(error));}
  },[catalog,commitGraphEdit,effectiveSelectedIds,language,setSelected]);
  const unpackSelectedCluster=useCallback((id:string)=>{
    const g=graphRef.current,next=unpackBlueprintCluster(g,id);
    if(next===g)return;
    if(activeClusterIdRef.current===id)setOpenClusterId(null);
    commitGraphEdit(g,next);setSelected(null);setClusterNotice(null);
  },[commitGraphEdit,setSelected]);
  const enterCluster=useCallback((id:string)=>{
    if(!proxyIdsRef.current.has(id))return;
    setSelected(null);setClusterNotice(null);setOpenClusterId(id);
  },[setSelected]);
  const exitCluster=useCallback(()=>{
    setSelected(null);setOpenClusterId(null);setClusterNotice(null);
  },[setSelected]);

  const specByKind = useMemo(() => {
    const m = new Map<string, NodeSpec>();
    [...catalog,...projection.specs].forEach((s) => m.set(s.kind, s));
    return m;
  }, [catalog,projection.specs]);

  const nodeById = useMemo(() => {
    const m = new Map<string, NodeInstance>();
    displayedGraph.nodes.forEach((n) => m.set(n.id, n));
    return m;
  }, [displayedGraph.nodes]);

  // Import warnings and evaluation results may describe a previous graph.
  // Resolve targets from the current document only, by ID rather than label.
  const unmapped = useMemo(() => displayedGraph.nodes.filter(n => isGhUnmappedKind(n.kind)), [displayedGraph.nodes]);
  const nextUnmapped = useMemo(() => {
    if (!unmapped.length) return undefined;
    const index = unmapped.findIndex(n => n.id === selectedNodeId);
    return unmapped[(index + 1) % unmapped.length];
  }, [unmapped, selectedNodeId]);

  /* One-pass connectivity index (inputs + outputs) shared by height,
     anchor, pin-connected and inline-control lookups. */
  const connectedPinIndex = useMemo(
    () => buildConnectedPinIndex(displayedGraph.wires),
    [displayedGraph.wires],
  );
  const connectedInputsByNodeId = connectedPinIndex.inputsByNodeId;
  const connectedOutputsByNodeId = connectedPinIndex.outputsByNodeId;

  const wireById = useMemo(() => {
    const m = new Map<string, Wire>();
    displayedGraph.wires.forEach((w) => m.set(w.id, w));
    return m;
  }, [displayedGraph.wires]);

  /* Per-kind pin lookup for wire type/title resolution (was a
     spec.inputs/outputs.find per wire per render). */
  const pinLookupByKind = useMemo(() => {
    const m = new Map<
      string,
      { inputs: Map<string, PinDef>; outputs: Map<string, PinDef> }
    >();
    for (const spec of [...catalog,...projection.specs]) {
      m.set(spec.kind, {
        inputs: new Map(spec.inputs.map((p) => [p.id, p] as const)),
        outputs: new Map(spec.outputs.map((p) => [p.id, p] as const)),
      });
    }
    return m;
  }, [catalog,projection.specs]);

  /* Cached node heights: one O(nodes x pins) pass per graph/spec/
     connectivity change, reused by culling, fit, minimap and layout
     instead of recomputing (with wire scans) on demand. */
  const nodeHeightById = useMemo(() => {
    const m = new Map<string, number>();
    for (const n of displayedGraph.nodes) {
      m.set(n.id, nodeHeight(specByKind.get(n.kind), n, connectedInputsByNodeId));
    }
    return m;
  }, [displayedGraph.nodes, specByKind, connectedInputsByNodeId]);

  /* Cached pin anchors for wire endpoints (see buildPinAnchorCache). */
  const pinAnchorCache = useMemo(
    () => buildPinAnchorCache(displayedGraph.nodes, specByKind, connectedInputsByNodeId),
    [displayedGraph.nodes, specByKind, connectedInputsByNodeId],
  );

  const specByKindRef = useRef(specByKind);
  specByKindRef.current = specByKind;
  const connectedInputsRef = useRef<ReadonlyMap<string, ReadonlySet<string>>>(
    connectedInputsByNodeId,
  );
  connectedInputsRef.current = connectedInputsByNodeId;

  const badges = useMemo(() => nodeDiagnostics(result?.diagnostics ?? []), [result?.diagnostics]);

  /* Q-23B: data-flow highlighting — selecting a node emphasizes its whole
     upstream/downstream neighbourhood and dims everything else. */
  const dataFlowHighlight = useMemo(
    () =>
      computeDataFlowHighlight(
        displayedGraph,
        selectedIds.length > 0 ? selectedIds : selectedNodeId ? [selectedNodeId] : [],
      ),
    [displayedGraph, selectedIds, selectedNodeId],
  );

  /* Q-23B: wire hover tooltip payload (source/target pin names + type). */
  const hoverWireInfo = useMemo(() => {
    if (!hoverWire) return null;
    const wire = wireById.get(hoverWire);
    if (!wire) return null;
    const info = describeWire(wire, displayedGraph, specByKind, language);
    const from = nodeById.get(wire.from_node), to = nodeById.get(wire.to_node);
    const source = from && pinLookupByKind.get(from.kind)?.outputs.get(wire.from_pin);
    const target = to && pinLookupByKind.get(to.kind)?.inputs.get(wire.to_pin);
    const sourceName = source ? blueprintPinLabel(source, language, from?.kind) : info.sourcePinName;
    const targetName = target ? blueprintPinLabel(target, language, to?.kind) : info.targetPinName;
    const sourceType = blueprintPinTypeLabel(info.pinType, language === "zh-CN");
    const targetType = blueprintPinTypeLabel(target?.pin_type ?? info.pinType, language === "zh-CN");
    return {...info, typeBadge: sourceType, text: `${info.sourceNodeLabel} · ${sourceName} (${sourceType}) → ${info.targetNodeLabel} · ${targetName} (${targetType})`};
  }, [displayedGraph, hoverWire, specByKind, language, wireById, nodeById, pinLookupByKind]);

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
      computeMinimapTransform(displayedGraph.nodes, { width: MINIMAP_W, height: MINIMAP_H }, {
        nodeWidth: NODE_WIDTH,
        heightForNode: minimapHeightForNode,
        padding: 8,
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [displayedGraph.nodes, minimapHeightForNode],
  );
  // Pan and zoom only change the viewport outline, not the map's node layer.
  // Keep the same React children so every wheel frame does not rebuild and
  // reconcile an SVG element for every node in a large graph.
  const minimapNodes = useMemo(() => {
    if (!showMinimap) return null;
    return displayedGraph.nodes.map((n) => {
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
    });
  }, [showMinimap, displayedGraph.nodes, minimapTransform, minimapHeightForNode, dataFlowHighlight, selectedNodeId]);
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
    const g = displayedGraphRef.current;
    if (!container || g.nodes.length === 0) {
      zoomFloorRef.current = 0.10;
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
      maxZoom: 1.05,
      heights,
    });
    zoomFloorRef.current = Math.min(0.10, fit.zoom);
    commitViewport({ x: fit.x, y: fit.y }, fit.zoom);
  }, [commitViewport]);

  // Auto-fit when a new graph loads (e.g. File -> Showcase). Keyed by
  // name + first node id so ordinary edits / drags / auto-layout do not
  // yank the viewport, while loading any showcase frames the whole graph.
  const graphFitKey = `${graph.name ?? ""}:${graphHistoryOwner?.session ? sessionToken(graphHistoryOwner.session) : ""}:${activeCluster?.id??""}`;
  const [fittedGraphKey, setFittedGraphKey] = useState<string | null>(null);
  const hasCanvasSize = containerSize.width >= 10 && containerSize.height >= 10;
  const drawGraph = hasCanvasSize && fittedGraphKey === graphFitKey;
  useLayoutEffect(() => {
    // Publish the graph only after Fit has picked between detailed and
    // overview nodes. While its width is unknown, the toolbar and grid
    // stay mounted but thousands of temporary controls are not created.
    if (!hasCanvasSize || fittedGraphKey === graphFitKey) return;
    fitView();
    setFittedGraphKey(graphFitKey);
  }, [graphFitKey, fittedGraphKey, fitView, hasCanvasSize]);

  /* Coalesce live drafts; discrete commands and completed pointer
     gestures record their own snapshots. */
  useEffect(() => {
    if (!ownsHistory() || (graphHistoryOwner && graphHistoryOwner.graph !== graph)) return;
    const previous = lastGraphRef.current;
    lastGraphRef.current = graph;
    if (applyingHistoryRef.current) {
      applyingHistoryRef.current = false;
      return;
    }
    if (previous === graph || numericScrub.current) return;
    const now = Date.now();
    if (now - lastHistoryPushAtRef.current < 500) return;
    lastHistoryPushAtRef.current = now;
    const groupsBefore = commentGroupsRef.current;
    setHistory((h) => pushEditorSnapshot(h, previous, groupsBefore, "graph"));
  }, [graph, graphHistoryOwner, ownsHistory]);

  const beginNumericScrub = () => {
    const g = graphHistoryOwner?.graph ?? graphRef.current;
    numericScrub.current = { before: g, latest: g };
  };
  const finishNumericScrub = (commit: boolean) => {
    const gesture = numericScrub.current;
    if (!gesture) return;
    numericScrub.current = null;
    const { before, latest } = gesture;
    if (before === latest) return;
    if (commit) {
      recordGraphEdit(before, latest);
      props.onScrubEnd?.();
    } else {
      lastGraphRef.current = before;
      onGraphChangeRef.current(before);
      if (autoEval) void onCompile();
    }
  };
  const scrubLifecycle: NumericScrubLifecycle = {
    onScrubStart: beginNumericScrub,
    onScrubEnd: finishNumericScrub,
    onScrubHistory: (redo) => redo ? redoBlueprint() : undoBlueprint(),
  };

  const updateNodeParam = useCallback((nodeId: string, pinId: string, value: PinValue, mode?: "scrub" | "literal") => {
    const gesture = mode === "scrub" ? numericScrub.current : null;
    const g = gesture?.latest ?? graphRef.current;
    const next: BlueprintGraph = {
      ...g,
      nodes: g.nodes.map((n) =>
        n.id === nodeId ? { ...n, params: { ...n.params, [pinId]: value } } : n,
      ),
    };
    if (gesture) gesture.latest = next;
    if (mode === "literal") recordGraphEdit(g, next);
    onGraphChangeRef.current(next, mode === "scrub" ? mode : undefined);
  }, [recordGraphEdit]);

  const parameterDescription=useMemo(()=>describeParameterSurface(graph,catalog),[graph,catalog]);
  const publicCount=parameterDescription.ok?parameterDescription.parameters.length:0;
  const publicByCluster=useMemo(()=>{const counts=new Map<string,number>();if(parameterDescription.ok)for(const p of parameterDescription.parameters)if(p.clusterId)counts.set(p.clusterId,(counts.get(p.clusterId)??0)+1);return counts;},[parameterDescription]);
  const renderPublicValue=(parameter:ParameterDescriptor)=>{
    const p=parameter,v=p.current;
    const label=p.label+(p.displayUnit&&p.displayUnit!=="unitless"?` (${p.displayUnit})`:p.storageUnit&&p.storageUnit!=="unitless"?` (${p.storageUnit})`:"");
    const write=(value:typeof v,mode:"scrub"|"literal"="literal")=>updateNodeParam(p.target.nodeId,p.target.paramKey,value,mode);
    const reset=p.defaultValue&&<button className="bp-btn" type="button" onClick={()=>write(p.defaultValue!)}>{language==="zh-CN"?"\u6062\u590d\u9ed8\u8ba4":"Reset"}</button>;
    if(p.control==="enum")return <><select aria-label={label} value={String(p.options!.findIndex(o=>o.value.kind===v.kind&&o.value.value===v.value))} onChange={e=>{const selected=p.options![Number(e.target.value)];if(selected)write(selected.value);}}>{!p.currentInOptions&&<option value="-1" disabled>{String(v.value)} (custom)</option>}{p.options!.map((o,i)=><option key={i} value={i}>{o.label}</option>)}</select>{reset}</>;
    if(v.kind==="Bool")return <><input type="checkbox" aria-label={label} checked={v.value} onChange={e=>write({kind:"Bool",value:e.target.checked})}/>{reset}</>;
    if(v.kind==="String")return <><input aria-label={label} key={p.id+v.value} defaultValue={v.value} onBlur={e=>{if(e.target.value!==v.value)write({kind:"String",value:e.target.value});}} onKeyDown={e=>{if(e.key==="Enter")e.currentTarget.blur();}}/>{reset}</>;
    const shown=displayNumber(v.value,p),node=graph.nodes.find(n=>n.id===p.target.nodeId),domain=node&&p.control==="slider"?sliderDomain(p,node):undefined;
    const integer=v.kind==="Int"&&displayNumber(1,p)===1;
    const change=(d:number,mode:"scrub"|"literal")=>{const value=storageNumber(d,p);if(value&&value.kind===v.kind)write(value,mode);};
    return <><NumericDraftInput literal isInt={integer} value={shown} ariaLabel={label} onCommit={d=>change(d,"literal")}/>{domain&&<DragBar language={language} value={shown} isInt={integer} min={domain[0]} max={domain[1]} bounded preferredStep={p.step!==undefined?displayNumber(p.step,p):v.kind==="Int"&&!integer?displayNumber(1,p):undefined} ariaLabel={label+" slider"} onChange={d=>change(d,"scrub")} {...scrubLifecycle}/>}<small>{label!==p.label?label.slice(p.label.length+1):""}</small>{reset}</>;
  };

  const deleteNode = useCallback(
    (nodeId: string) => {
      const g = graphRef.current;
      const ids=new Set(expandBlueprintClusterSelection(g,[nodeId]));
      if(!ids.size)return;
      commitGraphEdit(g, {
        ...g,
        nodes: g.nodes.filter((n) => !ids.has(n.id)),
        wires: g.wires.filter((w) => !ids.has(w.from_node) && !ids.has(w.to_node)),
      }, removeDeletedGroupMembers(commentGroupsRef.current, ids));
      setSelected(null);
    },
    [commitGraphEdit, setSelected],
  );

  /* P-3.5B: Grasshopper-style per-node preview eye (node.preview). */
  const toggleNodePreview = useCallback((nodeId: string) => {
    const g = graphRef.current;
    commitGraphEdit(g, {
      ...g,
      nodes: g.nodes.map((n) => {
        if (n.id !== nodeId) return n;
        return { ...n, preview: n.preview === false };
      }),
    });
  }, [commitGraphEdit]);

  const createWire = useCallback(
    (
      fromNode: string,
      fromPin: string,
      fromType: PinType,
      toNode: string,
      toPin: string,
      toType: PinType,
    ) => {
      const g = graphRef.current;
      const resolved=resolveCompatibleBlueprintWire(g,specByKindRef.current,
        {nodeId:fromNode,pinId:fromPin,pinType:fromType,direction:"Output"},
        {nodeId:toNode,pinId:toPin,pinType:toType,direction:"Input"});
      if(!resolved)return;
      const next = connectSingleInput(g, {
        id: uid("wire"),
        from_node: resolved.from.nodeId,
        from_pin: resolved.from.pinId,
        to_node: resolved.to.nodeId,
        to_pin: resolved.to.pinId,
      });
      commitGraphEdit(g, next);
    },
    [commitGraphEdit],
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
        if (e.pointerId !== drag.pointerId || !ownsNodeDrag(drag)) return;
        const dx = (e.clientX - drag.startX) / zoomRef.current;
        const dy = (e.clientY - drag.startY) / zoomRef.current;
        if (dx === drag.dx && dy === drag.dy) return;
        drag.dx = dx;
        drag.dy = dy;
        const before = drag.before;
        drag.latest = dx===0&&dy===0?before:positionBlueprintClusterProjection(before,
          new Map([...drag.positions].map(([id,orig])=>[id,[orig[0]+dx,orig[1]+dy] as [number,number]])));
        lastGraphRef.current = drag.latest;
        onGraphChangeRef.current(drag.latest);
      } else if (drag.kind === "wire") {
        const rect = containerRef.current?.getBoundingClientRect();
        if (!rect) return;
        const wx = (e.clientX - rect.left - panRef.current.x) / zoomRef.current;
        const wy = (e.clientY - rect.top - panRef.current.y) / zoomRef.current;
        const next = { ...drag, x: wx, y: wy };
        dragRef.current = next;
        setWireDrag(next);
        const hit = pinFromPoint(e.clientX, e.clientY);
        const g=graphRef.current;
        const compat = hit && resolveCompatibleBlueprintWire(g,specByKindRef.current,
          {nodeId:drag.fromNode,pinId:drag.fromPin,pinType:drag.fromType,direction:drag.fromDirection},hit);
        const hov = hit&&compat ? { node: hit.nodeId, pin: hit.pinId } : null;
        setHoverPin((prev) =>
          prev?.node === hov?.node && prev?.pin === hov?.pin ? prev : hov,
        );
      }
    };

    const onUp = (e: PointerEvent) => {
      const drag = dragRef.current;
      if (drag?.kind === "node") {
        if (e.pointerId === drag.pointerId) finishNodeDrag(true);
        return;
      }
      if(drag?.kind==="pan")flushPendingViewport();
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

    const onCancel = (e: PointerEvent) => {
      const drag = dragRef.current;
      if (drag?.kind === "node" && e.pointerId === drag.pointerId) finishNodeDrag(false);
      else if (drag?.kind === "wire" || drag?.kind === "pan") {
        if(drag.kind==="pan")flushPendingViewport();
        dragRef.current = null;
        setWireDrag(null);
        setHoverPin(null);
      }
    };
    const endBlurredPan=()=>{
      // Some hosts lose pointer-up when switching windows/tabs. Only retire
      // a pan here; editing/wire cancellation retains its existing policy.
      if(dragRef.current?.kind!=="pan")return;
      flushPendingViewport();dragRef.current=null;
    };
    const onVisibility=()=>{if(document.hidden)endBlurredPan();};
    window.addEventListener("blur",endBlurredPan);
    document.addEventListener("visibilitychange",onVisibility);
    window.addEventListener("pointermove", onMove);
    window.addEventListener("pointerup", onUp);
    window.addEventListener("pointercancel", onCancel);
    return () => {
      window.removeEventListener("blur",endBlurredPan);
      document.removeEventListener("visibilitychange",onVisibility);
      window.removeEventListener("pointermove", onMove);
      window.removeEventListener("pointerup", onUp);
      window.removeEventListener("pointercancel", onCancel);
    };
  }, [createWire, finishNodeDrag, flushPendingViewport, ownsNodeDrag, setViewportLive]);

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
      if (e.target instanceof Element && e.target.closest(".bp-float-list-input")) return;
      const origin = menuOrigin.current;
      if (origin && atMenuOrigin(origin, e)) {
        closeMenu();
      } else if (e.target instanceof Element && e.target.closest(".bp-menu")) return;
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const next = computeWheelZoom(
        panRef.current,
        zoomRef.current,
        { x: e.clientX - rect.left, y: e.clientY - rect.top },
        e.deltaY,
        { minZoom: zoomFloorRef.current },
      );
      // Zoom is the only degree of freedom. At either clamp, a fresh pan
      // object (even with identical coordinates) would repaint the graph.
      if (next.zoom === zoomRef.current) return;
      setViewportLive(next.pan, next.zoom);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, [setViewportLive, closeMenu]);

  /* ---------------- keyboard ---------------- */
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.defaultPrevented || isCommandImeKey(e) || e.getModifierState("AltGraph") ||
        document.querySelector('dialog[open], [aria-modal="true"]:not([hidden])')) return;
      const rhino = viewportInteractionProfile()==="rhino";
      const pane=containerRef.current?.closest(".bp-root");
      if(!pane?.contains(document.activeElement)||!(e.target instanceof Node)||!pane.contains(e.target))return;
      if(isEditableTarget(e))return;
      if (e.key === "Escape") {
        e.preventDefault();
        closeMenu();
        finishNodeDragRef.current(false);
        if(dragRef.current?.kind==="pan")flushPendingViewport();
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
      if ((e.ctrlKey || e.metaKey) && !e.altKey && !isEditableTarget(e) && (!rhino || !e.repeat)) {
        const key = e.key.toLowerCase();
        if (key === "z") {
          e.preventDefault();
          if (e.shiftKey) redoBlueprint();
          else undoBlueprint();
        } else if (key === "y") {
          e.preventDefault();
          redoBlueprint();
        } else if (key === "d" && (!rhino || !e.shiftKey)) {
          e.preventDefault();
          duplicateNodes();
        } else if (key === "g" && (!rhino || !e.shiftKey)) {
          e.preventDefault();
          wrapSelectedInCommentGroup();
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedNodeId, deleteNode, deleteSelectedNodes, undoBlueprint, redoBlueprint, duplicateNodes, effectiveSelectedIds, fitView, wrapSelectedInCommentGroup, setSelected, closeMenu,flushPendingViewport]);

  /* ---------------- pointer starters ---------------- */
  const startNodeDrag = (e: React.PointerEvent, node: NodeInstance) => {
    if (e.button !== 0 || boundaryIdsRef.current.has(node.id)) return;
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
      setSelected(node.id,prevIds);
      memberIds = prevIds;
    } else {
      setSelected(node.id);
      memberIds = [node.id];
    }
    const before = graphRef.current;
    const members = new Set(memberIds);
    dragRef.current = {
      kind: "node",
      pointerId: e.pointerId,
      startX: e.clientX,
      startY: e.clientY,
      dx: 0,
      dy: 0,
      positions: new Map(displayedGraphRef.current.nodes.filter(n=>members.has(n.id)&&!boundaryIdsRef.current.has(n.id)).map(n=>[n.id,n.position])),
      session: documentDomain,
      before,
      latest: before,
    };
  };

  /** Body click selection: Shift toggles, plain click selects (keeps group drags). */
  const handleNodePointerSelect = (e: React.PointerEvent, node: NodeInstance) => {
    if (e.button !== 0 || boundaryIdsRef.current.has(node.id)) return;
    if (e.shiftKey) {
      toggleSelection(node.id);
      return;
    }
    const ids = effectiveSelectedIds();
    if (ids.includes(node.id) && ids.length > 1) {
      setSelected(node.id,ids);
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
    if(boundaryIdsRef.current.has(node.id))return;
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
    if (menu) closeMenu();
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

  const openNodeMenu = (locate = false) => {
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
    setMenu({ x: pos.x, y: pos.y, wx, wy, locate });
    setMenuSearch("");
    setMenuCategory("All");
  };
  const openAddNodeMenu = () => openNodeMenu();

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
    const g = graphRef.current;
    commitGraphEdit(g,addBlueprintClusterMembers({...g,nodes:[...g.nodes,node]},activeClusterIdRef.current,[node.id]));
    setSelected(node.id);
    closeMenu();
  };

  /* P-3.5B: spawn a ribbon component at the visible canvas center, nudged
     so repeated clicks never stack exactly on top of each other. */
  const spawnNodeAtViewCenter = (spec: NodeSpec) => {
    const rect = containerRef.current?.getBoundingClientRect();
    const cw = rect?.width ?? 800;
    const ch = rect?.height ?? 600;
    const footerHeight = containerRef.current?.querySelector(".bp-footer")?.getBoundingClientRect().height ?? 26;
    const scale = zoomRef.current;
    const { x: panX, y: panY } = panRef.current;
    const height = nodeHeight(spec, { id: "", kind: spec.kind, position: [0, 0], params: {} });
    const inset = 10;
    const initialX = Math.max(inset, (cw - NODE_WIDTH * scale) / 2);
    const initialY = Math.max(inset, (ch - footerHeight - inset - height * scale) / 2);
    const overlaps = (x: number, y: number) => displayedGraphRef.current.nodes.some(n =>
      Math.abs(n.position[0] - x) < NODE_WIDTH + 16 && Math.abs(n.position[1] - y) < 110);
    // Keep the header and first port clear of the footer even when a
    // narrow split/ribbon leaves too little height for all inline inputs.
    const usableBottom = ch - footerHeight - inset;
    const maxX = Math.max(inset, cw - NODE_WIDTH * scale - inset);
    const maxY = Math.max(inset, usableBottom - Math.min(height, 115) * scale);
    for (const offset of [0, 28, -28, 56, -56, 84, -84, 112, -112]) {
      const x = (Math.min(maxX, Math.max(inset, initialX + offset)) - panX) / scale;
      const y = (Math.min(maxY, Math.max(inset, initialY + offset)) - panY) / scale;
      if (!overlaps(x, y)) { spawnNode(spec, x, y); return; }
    }
    // A full viewport should still allow insertion. A small offset retains
    // access to the latest node without pushing its first port below the fold.
    const nudge = graphRef.current.nodes.length % 8;
    spawnNode(spec, (Math.min(maxX, initialX + 8 * nudge) - panX) / scale,
      (Math.min(maxY, initialY + 3 * nudge) - panY) / scale);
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
    commitGraphEdit(g,addBlueprintClusterMembers({...g,nodes:[...g.nodes,sourceNode,targetNode],wires},
      activeClusterIdRef.current,[sourceNode.id,targetNode.id]));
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
    const display=displayedGraphRef.current;
    const positions = dagHierarchicalLayout(display.nodes, display.wires, {
      nodeWidth: NODE_WIDTH,
      columnGap: 80,
      rowGap: 52,
      originX: 48,
      originY: 36,
      heightForNode: (n) =>
        nodeHeightById.get(n.id) ??
        nodeHeight(specByKind.get(n.kind), n, connectedInputsByNodeId),
    });
    commitGraphEdit(g,positionBlueprintClusterProjection(g,positions));
  };

  const saveJson = () => {
    const blob = new Blob([serializeStandaloneBlueprint(graph, commentGroups)], { type: "application/json" });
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
  const pinHelpTrigger = (kind: string, pin: PinDef, connected: boolean) => ({
    ...blueprintHelpTrigger(kind),
    "data-bp-help-pin": pin.id,
    "data-bp-help-direction": pin.direction,
    "data-bp-help-connected": String(connected),
  });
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
      ...pinHelpTrigger(node.kind, pin, connected),
      "data-bp-pin": "1",
      "data-node-id": node.id,
      "data-pin-id": pin.id,
      "data-pin-type": pin.pin_type,
      "data-pin-dir": direction,
      disabled: projection.boundaryIds.has(node.id),
      onPointerDown: (e: React.PointerEvent) => startPinDrag(e, node, pin, direction),
    } as const;

    if (pin.pin_type === "Exec") {
      return (
        <button type="button" {...common} aria-label={`${blueprintPinLabel(pin, language, node.kind)} · ${language === "zh-CN" ? "执行端口" : "exec pin"}`}>
          <span className={`bp-pin-exec${connected ? " is-filled" : ""}`}>
            <span className="bp-pin-exec__inner" />
          </span>
        </button>
      );
    }
    return (
      <button type="button" {...common} aria-label={`${blueprintPinLabel(pin, language, node.kind)} · ${blueprintPinTypeLabel(pin.pin_type, language === "zh-CN")}`}>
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
  const renderLiteralBody = (node: NodeInstance, spec: NodeSpec | undefined) => {
    const editor = blueprintLiteralEditor(node.kind);
    if (!editor) return null;
    const pin = spec?.outputs.find((p) => p.id === editor.pin && p.pin_type === editor.type);
    if (!pin) return null;
    const label = `${getReadableNodeTitle(node, spec, language)} ${blueprintPinLabel(pin, language, node.kind)}`;
    const authored = node.params[editor.pin];
    const value = authored?.kind === editor.type ? authored : pin.default_value;
    if (editor.type === "FloatList") {
      return <BlueprintFloatListInput value={value?.kind === "FloatList" ? value.value : []}
        label={label} zh={language === "zh-CN"}
        onCommit={(next) => updateNodeParam(node.id, editor.pin, { kind: "FloatList", value: next }, "literal")} />;
    }
    if (editor.type === "BoolList") {
      return <BlueprintBoolListInput value={value?.kind === "BoolList" ? value.value : []}
        label={label} zh={language === "zh-CN"}
        onCommit={(next) => updateNodeParam(node.id, editor.pin, {kind:"BoolList",value:next}, "literal")} />;
    }
    return (
      <NumericDraftInput
        literal
        value={value?.kind === editor.type ? value.value : 0}
        isInt={editor.type === "Int"}
        ariaLabel={label}
        onCommit={(next) => updateNodeParam(node.id, editor.pin, { kind: editor.type, value: next }, "literal")}
      />
    );
  };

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
            ariaLabel={`${getReadableNodeTitle(node, spec, language)} ${language === "zh-CN" ? "数值" : "value"}`}
            title={t(language, "bp.valueHint")}
            onCommit={commit}
          />
          <span className="bp-slider-readout">{isInt ? Math.round(val) : Number(val.toFixed(3))}</span>
        </div>
        <DragBar language={language}
          value={val}
          isInt={isInt}
          min={min}
          max={max}
          bounded
          ariaLabel={`${getReadableNodeTitle(node, spec, language)} ${t(language, "bp.dragBar")}`}
          onChange={(value) => commit(value, "scrub")}
          {...scrubLifecycle}
        />
        <div className="bp-slider-body__bounds">
          <NumericDraftInput
            value={min}
            isInt={isInt}
            className="bp-num-input bp-num-input--bound"
            ariaLabel={`${getReadableNodeTitle(node, spec, language)} ${language === "zh-CN" ? "下限" : "minimum"}`}
            title={t(language, "bp.rangeMin")}
            onCommit={(v) =>
              updateNodeParam(node.id, "min", isInt ? { kind: "Int", value: Math.round(v) } : { kind: "Float", value: v })
            }
          />
          <span className="bp-slider-body__bounds-dash">…</span>
          <NumericDraftInput
            value={max}
            isInt={isInt}
            className="bp-num-input bp-num-input--bound"
            ariaLabel={`${getReadableNodeTitle(node, spec, language)} ${language === "zh-CN" ? "上限" : "maximum"}`}
            title={t(language, "bp.rangeMax")}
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
              ariaLabel={blueprintPinLabel(pin, language, node.kind)}
              onCommit={(v) =>
                updateNodeParam(node.id, pin.id, {
                  kind: isInt ? "Int" : "Float",
                  value: isInt ? Math.round(v) : v,
                } as PinValue)
              }
            />
            <DragBar language={language}
              value={val}
              isInt={isInt}
              min={min}
              max={max}
              ariaLabel={`${blueprintPinLabel(pin, language, node.kind)} ${t(language, "bp.dragBar")}`}
              onChange={(v) =>
                updateNodeParam(node.id, pin.id, {
                  kind: isInt ? "Int" : "Float",
                  value: v,
                } as PinValue, "scrub")
              }
              {...scrubLifecycle}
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
              {t(language, val ? "bp.true" : "bp.false")}
            </button>
          </div>
        );
      }
      case "String": {
        const modes = pin.id === "mode" ? roofCurveModeChoices(node.kind) : [];
        if (modes.length) return <select className="bp-text-input" aria-label={blueprintPinLabel(pin, language, node.kind)}
          value={roofCurveMode(node,connectedInputsByNodeId.get(node.id))}
          onPointerDown={stop} onKeyDown={stopViewportToolKeys}
          onChange={e=>updateNodeParam(node.id,pin.id,{kind:"String",value:e.target.value})}>
          <option value="" disabled>{roofCurveModeLabel("",language==="zh-CN")}</option>
          {modes.map(mode=><option key={mode} value={mode}>{roofCurveModeLabel(mode,language==="zh-CN")}</option>)}
        </select>;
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
              aria-label={blueprintPinLabel(pin, language, node.kind)}
            />
          </div>
        );
      }
      case "Interval": {
        const interval = intervalInput(node, pin);
        if (!interval) return null;
        return (
          <div className="bp-control bp-control--vec3" onPointerDown={stop}>
            {(["start", "end"] as const).map((key) => {
              const label = language === "zh-CN" ? (key === "start" ? "起点" : "终点") : key;
              return <div className="bp-vec-axis" key={key}>
                <span>{label}</span>
                <NumericDraftInput literal value={interval[key]} className="bp-vec-input"
                  ariaLabel={`${blueprintPinLabel(pin, language, node.kind)} ${label}`} onCommit={(value) =>
                    updateNodeParam(node.id, pin.id, { kind: "Interval", value: { ...interval, [key]: value } })} />
              </div>;
            })}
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
        const setAxis = (key: "x" | "y" | "z", v: number, mode?: "scrub") =>
          updateNodeParam(node.id, pin.id, { kind: "Vec3", value: { ...vec, [key]: v } }, mode);
        const axis = (key: "x" | "y" | "z") => {
          const v = Number.isFinite(vec[key]) ? vec[key] : 0;
          const { min, max } = axisScrubRange(v);
          return (
            <div key={key} className={`bp-vec-axis is-${key}`}>
              <AxisScrubLabel language={language} axis={key} value={v} onChange={(nv) => setAxis(key, nv, "scrub")} {...scrubLifecycle} />
              <NumericDraftInput
                value={v}
                className="bp-vec-input"
                lengthNotice={lengthNotice}
                ariaLabel={`${blueprintPinLabel(pin, language, node.kind)} ${key}`}
                title={`${blueprintPinLabel(pin, language, node.kind)} ${key.toUpperCase()} · ${language === "zh-CN" ? "拖动坐标调整" : `drag ${key.toUpperCase()} to scrub`}`}
                onCommit={(nv) => setAxis(key, nv)}
              />
              <DragBar language={language}
                value={v}
                min={min}
                max={max}
                ariaLabel={`${blueprintPinLabel(pin, language, node.kind)} ${key} ${t(language, "bp.dragBar")}`}
                onChange={(nv) => setAxis(key, nv, "scrub")}
                {...scrubLifecycle}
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
  const catalogSearch = menu?.locate ? "" : menuSearch;
  const { menuGroups, menuCategoryCounts, menuMatchTotal } = useMemo(() => {
    const { matches: searchMatches, exact } = menuIndex.query(catalogSearch);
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
  }, [menuIndex, catalogSearch, menuCategory]);
  const locatedNodeGroups = useMemo(() => menu?.locate ? buildBlueprintNodeGroupLabels(commentGroups) : undefined,
    [menu?.locate, commentGroups]);
  const locatedNodes = useMemo(() => menu?.locate ? locateBlueprintNodes(graph.nodes, specByKind, menuSearch, locatedNodeGroups) : [],
    [menu?.locate, graph.nodes, specByKind, menuSearch, locatedNodeGroups]);
  // A named real node may be hidden inside a packed cluster, or outside the
  // current inner view. Switch scope first; focus only after its fit is ready.
  const pendingLocate=useRef<{id:string;scope:string|null}|null>(null);
  const focusVisibleNode=useCallback((id:string)=>{
    const node=nodeById.get(id),rect=containerRef.current?.getBoundingClientRect();
    if(!node||!rect?.width||!rect.height)return;
    const height=nodeHeightById.get(id)??nodeHeight(specByKind.get(node.kind),node,connectedInputsByNodeId);
    const fit=computeFitTransform([node],rect.width,rect.height,{padding:24,minZoom:0.10,maxZoom:1,heights:new Map([[id,height]])});
    setSelected(id);commitViewport({x:fit.x,y:fit.y},fit.zoom);
  },[nodeById,nodeHeightById,specByKind,connectedInputsByNodeId,setSelected,commitViewport]);
  const focusExistingNode=(id:string)=>{
    const owner=graph.clusters?.find(c=>c.nodeIds.includes(id))?.id??null;
    if(owner!==(activeCluster?.id??null)){
      pendingLocate.current={id,scope:owner};setSelected(null);setOpenClusterId(owner);
    }else focusVisibleNode(id);
    closeMenu();
  };
  useLayoutEffect(()=>{
    const target=pendingLocate.current;
    if(!target||!drawGraph||target.scope!==(activeCluster?.id??null))return;
    pendingLocate.current=null;focusVisibleNode(target.id);
  },[drawGraph,activeCluster?.id,focusVisibleNode]);



  const bgStyle: React.CSSProperties = gridBackground(pan, zoom);

  /* ---------------- viewport culling ---------------- */
  /* Only nodes/wires intersecting the (overscanned) viewport are put in
     the DOM; everything else is skipped with an O(1) rect test against
     cached heights/anchors. Forced-visible: the selection, the hovered
     pin/wire endpoints, an in-progress wire source and any node being
     dragged — these must never vanish mid-gesture. An unmeasured or
     unframed canvas has no graph layers yet. */
  const viewportRect = visibleWorldRect(pan, zoom, containerSize, VIEWPORT_OVERSCAN_PX);
  // At widths below ~20 screen pixels, compact real-position nodes are
  // more useful than thousands of unreadable DOM form controls. All nodes
  // and wires remain in the authoritative graph and detail returns on zoom.
  const overviewMode = zoom * NODE_WIDTH < 20;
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
    for (const id of activeDrag.positions.keys()) forcedVisibleNodeIds.add(id);
  }
  const vacantCurve = (n: NodeInstance | undefined): n is NodeInstance =>
    isEmptyCurveSlot(n) && !connectedInputsByNodeId.has(n.id);
  const selectedSlot = selectedNodeId ? nodeById.get(selectedNodeId) : undefined;
  const getInputAnchor = useCallback((node: NodeInstance, pinId: string) =>
    pinAnchorCache.inputs.get(anchorCacheKey(node.id, pinId)) ??
    inputAnchor(specByKind.get(node.kind), node, pinId, connectedInputsByNodeId),
    [pinAnchorCache, specByKind, connectedInputsByNodeId]);
  const getOutputAnchor = useCallback((node: NodeInstance, pinId: string) =>
    pinAnchorCache.outputs.get(anchorCacheKey(node.id, pinId)) ??
    outputAnchor(specByKind.get(node.kind), node, pinId),
    [pinAnchorCache, specByKind]);
  const heightForNode = useCallback((node:NodeInstance)=>
    nodeHeightById.get(node.id) ?? estimatedNodeHeight(node),[nodeHeightById]);
  const editingLive=activeDrag?.kind==="node"||!!numericScrub.current;
  // Stable pan/zoom/hover frames query an immutable projected scope, not all
  // canonical nodes/wires. Graph edits and drags keep their original live
  // geometry path; small graphs do not pay an indexing setup cost.
  const viewportIndexes=useMemo(()=>{
    if(!drawGraph||editingLive||displayedGraph.nodes.length+displayedGraph.wires.length<1024)return;
    return {
      nodes:new BlueprintViewportIndex(displayedGraph.nodes,node=>{
        const h=heightForNode(node);
        return Number.isFinite(h)&&h>0?nodeWorldRect(node,h,NODE_WIDTH):undefined;
      }),
      wires:new BlueprintViewportIndex(displayedGraph.wires,wire=>{
        const from=nodeById.get(wire.from_node),to=nodeById.get(wire.to_node);
        return from&&to?wireWorldRect(getOutputAnchor(from,wire.from_pin),getInputAnchor(to,wire.to_pin)):undefined;
      }),
    };
  },[drawGraph,editingLive,displayedGraph.nodes,displayedGraph.wires,heightForNode,nodeById,getOutputAnchor,getInputAnchor]);
  const nodeCandidates=viewportIndexes?.nodes.candidates(viewportRect,forcedVisibleNodeIds)??displayedGraph.nodes;
  const visibleNodes=drawGraph?nodeCandidates.filter(node=>forcedVisibleNodeIds.has(node.id)||
    isNodeInViewport(node,heightForNode(node),viewportRect,NODE_WIDTH)):[];
  const wireCandidates=viewportIndexes?.wires.candidates(viewportRect,hoverWire?new Set([hoverWire]):undefined)??displayedGraph.wires;
  useLayoutEffect(()=>{
    committedViewportRef.current={pan,zoom,coverage:drawGraph&&overviewMode&&!showMinimap&&viewportIndexes&&viewportRect?
      {rect:viewportRect,size:containerSize,zoom}:undefined};
    // React may commit an unrelated render while a pure pan is deferred.
    // Keep JSX state-based; restore the latest live transform before paint
    // rather than reading a potentially stale mutable ref during rendering.
    const live=panRef.current;
    if(live.x!==pan.x||live.y!==pan.y||zoomRef.current!==zoom)applyViewportToDom(live,zoomRef.current);
  },[pan,zoom,drawGraph,overviewMode,showMinimap,viewportIndexes,viewportRect,containerSize,applyViewportToDom]);
  // Geometry of the viewport only determines membership. A node whose
  // content and handlers did not change can keep its last committed React
  // element (and controls) when pan/zoom leaves it mounted.
  const nodeVisualOwner = useMemo(() => ({
    graph, displayedGraph, catalog, language, result, selectedNodeId, selectedIds, hoverPin, overviewMode,
    documentDomain, graphHistoryOwner, autoEval, onCompile,
    onFillCurveSlot: props.onFillCurveSlot, onScrubEnd: props.onScrubEnd,
    onSelectedNodeChange: props.onSelectedNodeChange,
  }), [graph, displayedGraph, catalog, language, result, selectedNodeId, selectedIds, hoverPin, overviewMode,
    documentDomain, graphHistoryOwner, autoEval, onCompile,
    props.onFillCurveSlot, props.onScrubEnd, props.onSelectedNodeChange]);
  const committedVisibleNodes = useRef<{
    owner: typeof nodeVisualOwner;
    elements: Map<string, React.ReactElement>;
  } | null>(null);
  const priorVisibleNodes = committedVisibleNodes.current?.owner === nodeVisualOwner
    ? committedVisibleNodes.current.elements
    : undefined;
  const nextVisibleNodes = new Map<string, React.ReactElement>();
  const overviewWireZoom=overviewMode?zoom:null;
  const wireVisualOwner=useMemo(()=>({displayedGraph,catalog,language,hoverWire,dataFlowHighlight,overviewMode,overviewWireZoom,commitGraphEdit}),
    [displayedGraph,catalog,language,hoverWire,dataFlowHighlight,overviewMode,overviewWireZoom,commitGraphEdit]);
  const committedVisibleWires=useRef<{owner:typeof wireVisualOwner;elements:Map<string,React.ReactElement>}|null>(null);
  const priorVisibleWires=committedVisibleWires.current?.owner===wireVisualOwner?committedVisibleWires.current.elements:undefined;
  const nextVisibleWires=new Map<string,React.ReactElement>();
  useLayoutEffect(() => {
    // Only a committed render may seed the next one. A culled element
    // leaves this cache, so its lifetime is no larger than the viewport.
    committedVisibleNodes.current = { owner: nodeVisualOwner, elements: nextVisibleNodes };
    committedVisibleWires.current = {owner:wireVisualOwner,elements:nextVisibleWires};
  }, [nodeVisualOwner, nextVisibleNodes,wireVisualOwner,nextVisibleWires]);

  return (
    <div className="bp-root" ref={rootRef}>
      <BlueprintHelpOverlay root={rootRef} catalog={specByKind} language={language} />
      {/* ---------- Toolbar ---------- */}
      <div className="bp-toolbar">
        <button
          type="button"
          className="bp-btn bp-btn--compile"
          style={{ padding: "3px 7px", fontSize: 11 }}
          onClick={() => void onCompile()}
          disabled={compiling}
          title={t(language, "bp.compileHint")}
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
          title={t(language, "bp.autoHint")}
        >
          <span className="bp-switch__track">
            <span className="bp-switch__knob" />
          </span>
          {t(language, "bp.autoEvalShort")}
        </button>

        {canInsertGuardrailExample(graph,catalog) && commentGroups.length===0 && (
          <button
            type="button"
            className="bp-btn"
            disabled={compiling}
            title={language === "zh-CN" ? "在空白蓝图中载入可编辑栏杆，不烘焙几何" : "Load an editable guardrail into this empty blueprint, without baking geometry"}
            onClick={() => {
              const g=graphRef.current;
              const example=createGuardrailExample(g,catalog);
              if(!example || commentGroups.length) return;
              setSelected(null);
              commitGraphEdit(g,example);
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
            onClick={() => focusExistingNode(nextUnmapped.id)}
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
        {props.previewMoveMode&&<label className="bp-btn" data-blueprint-preview-mode>
          {language==="zh-CN"?"预览移动":"Preview Move"}
          <select data-testid="bp-preview-move-mode" value={props.previewMoveMode.value}
            onChange={e=>props.previewMoveMode?.change(e.currentTarget.value==="independent"?"independent":"linked")}>
            <option value="linked">{language==="zh-CN"?"同步蓝图":"Edit Blueprint"}</option>
            <option value="independent">{language==="zh-CN"?"独立精确副本":"Independent exact copy"}</option>
          </select>
        </label>}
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
          disabled={!props.onBakeToScene || (!selectedNodeId && !selectedIds.length) || compiling}
          onClick={() => props.onBakeToScene?.({kind:"selected",nodeIds:expandBlueprintClusterSelection(graphRef.current,effectiveSelectedIds())})}
          title={language === "zh-CN" ? "仅烘焙选中节点的当前输出" : "Bake only the selected nodes' current outputs"}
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
          title={t(language, "bp.undoHint")}
          aria-label={t(language, "bp.undo")}
        >
          <Undo2 size={14} />
        </button>
        <button
          type="button"
          className="bp-btn"
          style={{ padding: "3px 7px", fontSize: 11 }}
          onClick={redoBlueprint}
          disabled={!ownsHistory() || history.future.length === 0}
          title={t(language, "bp.redoHint")}
          aria-label={t(language, "bp.redo")}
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
            title={t(language, "bp.arrangeHint")}
          >
            {t(language, "bp.arrange")}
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
                onClick={() => { duplicateNodes(); setArrangeOpen(false); }}
                disabled={selectedIds.length === 0 && !selectedNodeId}
                title={language === "zh-CN" ? "复制选中（Ctrl+D）" : "Duplicate selection (Ctrl+D)"}
                aria-label={language === "zh-CN" ? "复制选中" : "Duplicate selection"}
              >
                <Copy size={14} /> {language === "zh-CN" ? "复制" : "Duplicate"}
              </button>
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { wrapSelectedInCommentGroup(); setArrangeOpen(false); }}
                disabled={selectedIds.length === 0 && !selectedNodeId}
                title={t(language, "bp.commentHint")}
              >
                {t(language, "bp.comment")}
              </button>
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { applyAlign("left"); setArrangeOpen(false); }}
                disabled={(selectedIds.length > 0 ? selectedIds.length : selectedNodeId ? 1 : 0) < 2}
                title={t(language, "bp.leftHint")}
              >
                {t(language, "bp.left")}
              </button>
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { applyAlign("top"); setArrangeOpen(false); }}
                disabled={(selectedIds.length > 0 ? selectedIds.length : selectedNodeId ? 1 : 0) < 2}
                title={t(language, "bp.topHint")}
              >
                {t(language, "bp.top")}
              </button>
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { applyAlign("distribute"); setArrangeOpen(false); }}
                disabled={(selectedIds.length > 0 ? selectedIds.length : selectedNodeId ? 1 : 0) < 3}
                title={t(language, "bp.distributeHint")}
              >
                {t(language, "bp.distribute")}
              </button>
              <button
                type="button"
                role="menuitem"
                className="bp-btn"
                style={{ padding: "3px 7px", fontSize: 11, textAlign: "left" }}
                onClick={() => { saveJson(); setArrangeOpen(false); }}
                title={t(language, "bp.saveHint")}
              >
                <Save size={14} /> {t(language, "bp.save")}
              </button>
            </div>
          )}
        </div>
        {activeCluster ? <button type="button" className="bp-btn" data-testid="bp-cluster-back"
          onClick={exitCluster}>{language==="zh-CN"?"返回蓝图":"Back to Blueprint"} · {activeCluster.name}</button> : <>
          <button type="button" className="bp-btn" data-testid="bp-cluster-pack"
            disabled={!effectiveSelectedIds().length||effectiveSelectedIds().some(id=>projection.proxyIds.has(id))}
            onClick={packSelectedCluster}>{language==="zh-CN"?"打包组件":"Pack Cluster"}</button>
          {selectedNodeId&&projection.proxyIds.has(selectedNodeId)&&<button type="button" className="bp-btn"
            data-testid="bp-cluster-unpack" onClick={()=>unpackSelectedCluster(selectedNodeId)}>{language==="zh-CN"?"解包组件":"Unpack Cluster"}</button>}
        </>}
        <button
          type="button"
          className="bp-btn"
          style={{ padding: "3px 7px", fontSize: 11 }}
          onClick={fitView}
          title={t(language, "bp.fitHint")}
        >
          {t(language, "bp.fit")}
        </button>

        <button type="button" className="bp-btn" data-testid="bp-public-parameters-toggle" aria-expanded={publicParametersOpen} onClick={()=>setPublicParametersOpen(x=>!x)}>{language==="zh-CN"?"\u516c\u5f00\u53c2\u6570":"Public Parameters"} · {publicCount}</button>
        <span className="bp-toolbar__spacer" />

        <button type="button" className="bp-btn" style={{ padding: "3px 7px", fontSize: 11 }} onClick={() => openNodeMenu(true)}
          title={language === "zh-CN" ? "搜索并定位当前蓝图中已放置的节点（名称、分组、类型或 ID）" : "Find and zoom to an existing node by name, group, type or ID"}>
          <Search size={14} /> {language === "zh-CN" ? "定位节点" : "Find Node"}
        </button>
        <button type="button" className="bp-btn" style={{ padding: "3px 7px", fontSize: 11 }} onClick={openAddNodeMenu} title={t(language, "bp.addHint")}>
          <Plus size={14} /> {t(language, "blueprint.addNode", "Add Node")}
        </button>
        <button type="button" className="bp-btn" style={{ padding: "3px 7px", fontSize: 11 }} onClick={autoLayout} title={t(language, "bp.layoutHint")}>
          <LayoutGrid size={14} /> {t(language, "bp.autoLayout", "Auto-Layout")}
        </button>
        <button
          type="button"
          className="bp-btn"
          style={{ padding: "3px 7px", fontSize: 11 }}
          onClick={() => ghFileInputRef.current?.click()}
          title={t(language, "bp.importHint")}
        >
          <Upload size={14} /> {t(language, "bp.importGh")}
        </button>
        <button type="button" className="bp-btn" style={{ padding: "3px 7px", fontSize: 11 }} data-testid="bp-export-ghx-btn" onClick={exportGhx} title={t(language, "bp.exportHint")}>{t(language, "bp.exportGh")}</button>
        <button
          type="button"
          style={{ padding: "3px 7px", fontSize: 11 }}
          className={`bp-btn${showMinimap ? " is-on" : ""}`}
          aria-pressed={showMinimap}
          onClick={() => {flushPendingViewport();setShowMinimap((v) => !v);}}
          title={t(language, "bp.minimapHint")}
        >
          {t(language, "bp.minimap")}
        </button>
        <input
          ref={ghFileInputRef}
          type="file"
          accept=".gh,.ghx"
          aria-label={t(language, "bp.importAria")}
          style={{ display: "none" }}
          onChange={(e) => {
            const file = e.target.files?.[0];
            e.target.value = "";
            if (file) void importGhFile(file);
          }}
        />
      </div>

      {clusterNotice&&<div role="status" style={{padding:"4px 8px",color:"#fbbf24"}}>{clusterNotice}</div>}
      <GrasshopperRibbon catalog={catalog} language={language} categoryColors={CATEGORY_COLORS}
        onInsert={spawnNodeAtViewCenter} data-testid="gh-component-ribbon" />

      {publicParametersOpen&&<BlueprintPublicParameterPanel graph={graph} catalog={catalog} language={language}
        selectedNode={graph.nodes.find(n=>n.id===selectedNodeId)} clusterId={activeCluster?.id??graph.clusters?.find(c=>c.id===selectedNodeId)?.id??null}
        allocate={()=>uid("public_parameter")} onGraphEdit={(next,expected)=>{if(graphRef.current!==expected)return false;commitGraphEdit(expected,next);return true;}} renderValue={renderPublicValue}/>}

      {/* ---------- Canvas ---------- */}
      <div
        className="bp-canvas"
        ref={containerRef}
        tabIndex={-1}
        onPointerDownCapture={event=>{
          flushPendingViewport();
          if(event.button!==0||isEditableTarget(event))return;
          const target=event.target;
          if(target instanceof Element&&target.closest("input, textarea, select, [contenteditable], button, a[href]"))return;
          event.currentTarget.focus({preventScroll:true});
        }}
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
            if(graph.clusters?.length&&!group.nodeIds.some(id=>nodeById.has(id)))return null;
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
              }}
            >
              <div
                style={{
                  position: "relative",
                  zIndex: 1,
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
                title={language === "zh-CN" ? `${group.label} · ${group.nodeIds.length} 个节点，单击选中该组` : `${group.label} · ${group.nodeIds.length} node(s) — click to select group`}
                onPointerDown={(e) => {
                  e.stopPropagation();
                  if (e.button === 0) {
                    const ids = group.nodeIds.filter(id => nodeById.has(id));
                    containerRef.current?.focus({ preventScroll: true });
                    setSelected(ids[0] ?? null, ids);
                  }
                }}
              >
                <span>{group.label}</span>
                <span style={{ opacity: 0.75, fontWeight: 400 }}>({group.nodeIds.length})</span>
                <button
                  type="button"
                  aria-label={`${t(language, "bp.removeComment")} · ${group.label}`}
                  title={t(language, "bp.removeComment")}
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
                    commitGroupEdit(commentGroupsRef.current.filter((g) => g.id !== group.id));
                  }}
                >
                  <X size={12} />
                </button>
              </div>
            </div>
            );
          })}
          {drawGraph && <>
          <svg className="bp-wires" aria-hidden="true">
            {wireCandidates.map((w) => {
              const fromNode = nodeById.get(w.from_node);
              const toNode = nodeById.get(w.to_node);
              if (!fromNode || !toNode) return null;
              const a = getOutputAnchor(fromNode, w.from_pin);
              const b = getInputAnchor(toNode, w.to_pin);
              /* Cull by the bezier control-box: a wire crossing the
                 viewport with both endpoints offscreen stays visible,
                 a wholly offscreen wire costs one O(1) test. */
              if (hoverWire !== w.id && !isWireInViewport(a, b, viewportRect)) return null;
              const cached = priorVisibleWires?.get(w.id);
              if(cached){nextVisibleWires.set(w.id,cached);return cached;}
              const fromSpec = specByKind.get(fromNode.kind);
              const toSpec = specByKind.get(toNode.kind);
              const d = bezierPath(a.x, a.y, b.x, b.y);
              const fromPin = pinLookupByKind.get(fromNode.kind)?.outputs.get(w.from_pin);
              const pType: PinType = fromPin?.pin_type ?? "Geometry";
              const color = PIN_COLORS[pType];
              const isExec = pType === "Exec";
              if (overviewMode) {const element=<path key={w.id} d={d} className="bp-wire"
                style={{ stroke: isExec ? "#f5f7fa" : color, strokeWidth: 0.35 / zoom, opacity: 0.65, filter: "none", pointerEvents: "none" }} />; nextVisibleWires.set(w.id,element);return element;}
              const isHover = hoverWire === w.id;
              /* Q-23B: data-flow dimming + hover tooltip text (native <title>
                 plus the pill rendered below the world layer). */
              const inFlow = !dataFlowHighlight.active || dataFlowHighlight.wireIds.has(w.id);
              const toPin = pinLookupByKind.get(toNode.kind)?.inputs.get(w.to_pin);
              const wireTitle = `${getReadableNodeTitle(fromNode, fromSpec, language)} · ${
                fromPin ? blueprintPinLabel(fromPin, language, fromNode.kind) : w.from_pin
              } (${blueprintPinTypeLabel(pType, language === "zh-CN")}) → ${getReadableNodeTitle(toNode, toSpec, language)} · ${
                toPin ? blueprintPinLabel(toPin, language, toNode.kind) : w.to_pin
              } (${blueprintPinTypeLabel(toPin?.pin_type ?? pType, language === "zh-CN")})`;
              const crossesBoundary=projection.boundaryIds.has(w.from_node)||projection.boundaryIds.has(w.to_node);
              const cutHint=crossesBoundary?(language==="zh-CN"?" · 点击切断此线会断开外部连接":" · Cutting this wire disconnects the outer graph"):"";
              const element = (
                <g key={w.id}>
                  <title>{wireTitle+cutHint}</title>
                  <path
                    d={d}
                    className="bp-wire-hit"
                    onPointerDown={(e) => e.stopPropagation()}
                    onClick={(e) => {
                      e.stopPropagation();
                      const g = graphRef.current;
                      commitGraphEdit(g, {
                        ...g,
                        wires: g.wires.filter((x) => x.id !== w.id),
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
              nextVisibleWires.set(w.id,element);return element;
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

          {visibleNodes.map((node) => {
            const cached = priorVisibleNodes?.get(node.id);
            if (cached) {
              nextVisibleNodes.set(node.id, cached);
              return cached;
            }
            const spec = specByKind.get(node.kind);
            const isSelected = node.id === selectedNodeId || selectedIds.includes(node.id);
            const badge = badges.get(node.id);
            const isProxy=projection.proxyIds.has(node.id);
            const isBoundary=projection.boundaryIds.has(node.id);
            if (overviewMode) {
              const color = spec ? CATEGORY_COLORS[spec.category] : "#3a4654";
              const element=<div key={node.id}
                className={`bp-node${isSelected ? " is-selected" : ""}`}
                data-bp-id={node.id} data-bp-kind={node.kind} data-bp-overview="1"
                title={node.label ?? node.kind}
                style={{ left: node.position[0], top: node.position[1], zIndex: 2, width: NODE_WIDTH,
                  height: nodeHeightById.get(node.id) ?? estimatedNodeHeight(node),
                  background: color, opacity: isSelected ? 1 : 0.85,
                  borderRadius: 0, boxShadow: "none", borderWidth: 0 }}
                onPointerDown={(e) => handleNodePointerSelect(e, node)} />;
              nextVisibleNodes.set(node.id,element);return element;
            }
            /* Q-23B readability: bilingual title + semantic subtitle +
               one-line parameter capsule on every node. */
            const readableTitle = getReadableNodeTitle(node, spec, language);
            const subtitle = isProxy ? (language==="zh-CN"?"双击编辑内部图":"Double-click to edit inside") : isBoundary ?
              (language==="zh-CN"?"类型化边界端口":"Typed boundary ports") : props.onFillCurveSlot && vacantCurve(node)
              ? (language === "zh-CN" ? "先选 CAD 曲线，再点此节点选「复制选中曲线」" : "Select CAD curve → click this node → Copy")
              : semanticSubtitle(node, spec, language);
            const report=solverReports.get(node.id);
            const physics=report&&physicsReportPresentation(report,language);
            const mass=massReports.get(node.id);
            const quantities=mass&&massPropertiesPresentation(mass,language);
            const cluster=graph.clusters?.find(c=>c.id===node.id);
            const capsule=cluster?(language==="zh-CN"?`${cluster.nodeIds.length} \u8282\u70b9 \u00b7 ${cluster.ports.length} \u7aef\u53e3 \u00b7 ${publicByCluster.get(cluster.id)??0} \u516c\u5f00\u53c2\u6570`:
              `${cluster.nodeIds.length} nodes \u00b7 ${cluster.ports.length} ports \u00b7 ${publicByCluster.get(cluster.id)??0} public`):
              isBoundary?(language==="zh-CN"?"切线将断开外部连接":"Cutting disconnects outer graph"):physics?.text??quantities?.text??parameterSummary(node,spec,language);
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
            const previewOff = canPreviewNode && node.preview === false;
            const showPreviewEye = canPreviewNode && (node.kind === "vector.display" || node.preview !== undefined || previewedNodes.has(node.id));
            const previewTitle = language === "zh-CN"
              ? (previewOff ? "显示视口预览" : "隐藏视口预览")
              : (previewOff ? "Show viewport preview" : "Hide viewport preview");
            const element = (
              <div
                key={node.id}
                className={`bp-node${isSelected ? " is-selected" : ""}${badge ? badge.error ? " is-error" : " is-warning" : ""}`}
                data-bp-id={node.id}
                data-bp-kind={node.kind}
                data-bp-cluster={isProxy?"1":undefined}
                data-bp-boundary={isBoundary?"1":undefined}
                data-bp-flow={flowState}
                style={{
                  left: node.position[0],
                  top: node.position[1],
                  zIndex: 2,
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
                onDoubleClick={isProxy?(e)=>{if(!isEditableTarget(e)){e.stopPropagation();enterCluster(node.id);}}:undefined}
              >
                <div
                  className="bp-node__header"
                  style={{ background: spec ? CATEGORY_GRADIENTS[spec.category] : "#3a4654" }}
                  onPointerDown={(e) => startNodeDrag(e, node)}
                >
                  <span className="bp-node__title" {...blueprintHelpTrigger(node.kind)}>{readableTitle}</span>
                  {showPreviewEye && (
                    <button
                      type="button"
                      className="bp-btn"
                      style={{ padding: 4, flexShrink: 0 }}
                      title={previewTitle}
                      aria-label={previewTitle}
                      aria-pressed={!previewOff}
                      onPointerDown={(e) => e.stopPropagation()}
                      onKeyDown={stopViewportToolKeys}
                      onClick={(e) => { e.stopPropagation(); toggleNodePreview(node.id); }}
                    >
                      {previewOff ? <EyeOff size={13} /> : <Eye size={13} />}
                    </button>
                  )}
                  {isProxy||isBoundary?<span className="bp-node__badge">{isProxy?"CLUSTER":"PORT"}</span>:<>
                    {spec?.is_pure && <span className="bp-node__badge">{t(language, "bp.pure")}</span>}
                    {!spec?.is_pure && spec && <span className="bp-node__badge bp-node__badge--exec">{t(language, "bp.exec")}</span>}
                  </>}
                  {badge && (
                    <span className={`bp-node__badge bp-node__badge--${badge.error ? "err" : "warn"}`} title={badge.title}>
                      {t(language, badge.error ? "bp.error" : "bp.warning")}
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
                  data-bp-mass-report={quantities ? "ready" : undefined}
                  title={physics?.title??quantities?.title??capsule}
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
                      {hasSliderBody(node) ? renderSliderBody(node) : renderLiteralBody(node, spec)}
                      {blueprintVisibleInputs(spec?.inputs ?? [], node, connectedInputsByNodeId.get(node.id)).map((pin) => {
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
                              <span className="bp-pin-label" {...pinHelpTrigger(node.kind, pin, connected)}>
                                {blueprintPinLabel(pin, language, node.kind)}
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
                          <span className="bp-pin-label bp-pin-label--out"
                            {...pinHelpTrigger(node.kind, pin, pinConnected(connectedOutputsByNodeId, node.id, pin.id))}>
                            {blueprintPinLabel(pin, language, node.kind)}
                            {quantities?.port(pin.id)&&<span data-bp-quantity={pin.id} title={quantities.port(pin.id)}> {quantities.port(pin.id)?.split(" · ")[0]}</span>}
                          </span>
                          {renderPin(node, pin, "Output")}
                        </div>
                      ))}
                    </div>
                  </div>
                </div>
              </div>
            );
            nextVisibleNodes.set(node.id, element);
            return element;
          })}

          </>}

          {displayedGraph.nodes.length === 0 && (
            <div className="bp-empty">
              <strong>{language === "zh-CN" ? "空白蓝图" : "Empty blueprint"}</strong>
              <span>{language === "zh-CN" ? "双击或右击画布添加组件。从彩色输出端口拉线到输入端口。" : "Double-click or right-click the canvas to add a component. Drag from a coloured output port to an input to wire it."}</span>
            </div>
          )}
        </div>

        {/* ---------- Context menu ---------- */}
        {menu && (!menu.node || menu.node === nodeById.get(menu.node.id)) && (
          <div
            className="bp-menu"
            ref={menuRef}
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
                closeMenu();
                return;
              }
              if (e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
              const search = e.currentTarget.querySelector<HTMLInputElement>(".bp-menu__search input");
              if (menu.locate && e.key === "Enter" && e.target === search && locatedNodes[0]) {
                e.preventDefault();
                focusExistingNode(locatedNodes[0].id);
                return;
              }
              if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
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
                  onClick={() => { setSelected(menu.node!.id); closeMenu(); }}>
                  {language === "zh-CN" ? "仅选此节点" : "Select only this node"}
                </button>
                {projection.proxyIds.has(menu.node.id)&&<>
                  <button type="button" className="bp-menu__item" onClick={()=>{enterCluster(menu.node!.id);closeMenu();}}>{language==="zh-CN"?"编辑内部图":"Edit Cluster"}</button>
                  <button type="button" className="bp-menu__item" onClick={()=>{unpackSelectedCluster(menu.node!.id);closeMenu();}}>{language==="zh-CN"?"解包组件":"Unpack Cluster"}</button>
                </>}
                {!menu.node.kind.startsWith("event.") && !projection.boundaryIds.has(menu.node.id) && (
                  <button type="button" className="bp-menu__item"
                    onClick={() => { duplicateNodes(menu.node!.id); closeMenu(); }}>
                    {language === "zh-CN" ? "复制此节点" : "Duplicate this node"}
                  </button>
                )}
                <button type="button" className="bp-menu__item"
                  onClick={() => { fitView(); closeMenu(); }}>
                  {language === "zh-CN" ? "缩放至全部节点" : "Fit all nodes"}
                </button>
              </div>
            ) : menu.locate ? <>
              <div className="bp-menu__search">
                <Search size={14} />
                <input autoFocus value={menuSearch} onChange={e => setMenuSearch(e.target.value)} placeholder={language === "zh-CN" ? "名称、分组、类型或 ID…" : "Name, group, type or ID…"} aria-label={language === "zh-CN" ? "搜索已放置节点" : "Search existing nodes"} />
                <button type="button" className="bp-menu__close" onClick={closeMenu} aria-label={language === "zh-CN" ? "关闭菜单" : "Close menu"}><X size={14} /></button>
              </div>
              <div className="bp-menu__list" style={{ maxHeight: "min(360px, 55vh)", overflowY: "auto" }}>
                {!menuSearch.trim() ? <div className="bp-menu__empty">{language === "zh-CN" ? "输入节点名称、分组、类型或 ID" : "Enter a node name, group, type or ID"}</div>
                  : locatedNodes.length === 0 ? <div className="bp-menu__empty">{language === "zh-CN" ? "当前蓝图中未找到节点" : "No matching nodes in this blueprint"}</div>
                  : <><div className="bp-menu__group-title">{language === "zh-CN" ? `${locatedNodes.length} 个匹配` : `${locatedNodes.length} matches`}{locatedNodes.length > 100 && (language === "zh-CN" ? " · 显示前 100 项，请细化搜索" : " · Showing first 100; refine search")}</div>
                    {locatedNodes.slice(0, 100).map(node => {
                      const groups = locatedNodeGroups?.get(node.id)?.join(" / ");
                      const details = `${node.kind} · ${node.id}`;
                      return <button key={node.id} type="button" className="bp-menu__item" onClick={() => focusExistingNode(node.id)}>
                        <span className="bp-menu__item-title">{getReadableNodeTitle(node, specByKind.get(node.kind), language)}</span>
                        <span className="bp-menu__item-kind" style={{ maxWidth: "55%", overflow: "hidden", textOverflow: "ellipsis" }}
                          title={groups ? `${groups} · ${details}` : details}>{groups ?? details}</span>
                      </button>;
                    })}</>}
              </div>
            </> : <>
            <div className="bp-menu__search">
              <Search size={14} />
              <input
                autoFocus
                value={menuSearch}
                onChange={(e) => setMenuSearch(e.target.value)}
                placeholder={language === "zh-CN" ? "搜索组件…" : "Search actions…"}
                aria-label={language === "zh-CN" ? "搜索节点" : "Search nodes"}
              />
              <button type="button" className="bp-menu__close" onClick={closeMenu} aria-label={language === "zh-CN" ? "关闭菜单" : "Close menu"}>
                <X size={14} />
              </button>
            </div>
            <div
              className="bp-menu__chips"
              role="group"
              aria-label={language === "zh-CN" ? "按分类筛选节点" : "Filter nodes by category"}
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
                title={t(language, "bp.allHint")}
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
                {t(language, "bp.all")}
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
                    title={language === "zh-CN" ? `仅显示${blueprintCategoryLabel(cat, language)}节点` : `Show only ${cat} nodes`}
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
                    {blueprintCategoryLabel(cat, language)}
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
              {catalog.length === 0 && <div className="bp-menu__empty">{language === "zh-CN" ? "正在加载组件…" : "Loading node catalog…"}</div>}
              {catalog.length > 0 && menuGroups.length === 0 && (
                <div className="bp-menu__empty">
                  {language === "zh-CN" ? "未找到节点" : "No nodes match"}{menuSearch.trim() ? <> “{menuSearch}”</> : null}
                </div>
              )}
              {menuGroups.map((group) => (
                <div key={group.cat ?? "exact"} className="bp-menu__group">
                  <div className="bp-menu__group-title" style={{
                    background: group.cat ? CATEGORY_GRADIENTS[group.cat] : "var(--bg-2)",
                  }}>
                    {group.cat ? blueprintCategoryLabel(group.cat, language) : (language === "zh-CN" ? "精确匹配" : "Exact matches")}
                  </div>
                  {group.specs.map((spec) => (
                    <button
                      key={spec.kind}
                      type="button"
                      className="bp-menu__item"
                      onClick={() => spawnNode(spec, menu.wx, menu.wy)}
                      {...blueprintHelpTrigger(spec.kind)}
                    >
                      <span className="bp-menu__item-title">{/[一-龥]/.test(menuSearch) ? menuIndex.title(spec) : offsetMenuTitle(spec, language)}</span>
                      <span className="bp-menu__item-kind">{spec.kind}</span>
                      {spec.is_pure && <span className="bp-menu__item-pure">{language === "zh-CN" ? "纯计算" : "pure"}</span>}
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
        {showMinimap && displayedGraph.nodes.length > 0 && (
          <div
            className="bp-minimap"
            data-bp-minimap="1"
            title={t(language, "bp.minimapPan")}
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
              {minimapNodes}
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
            title={t(language, "bp.shortcuts")}
          >
            {!!graph.clusters?.length&&<span className="bp-overlay__stats" data-testid="bp-cluster-view-count">
              {language==="zh-CN"?`${displayedGraph.nodes.length} 个可见节点 · ${graph.clusters.length} 个组件组`:
                `${displayedGraph.nodes.length} visible nodes · ${graph.clusters.length} clusters`}
            </span>}
            <span className="bp-overlay__stats">{language === "zh-CN" ? `${graph.nodes.length} 个节点 · ${graph.wires.length} 条连线${commentGroups.length ? ` · ${commentGroups.length} 个注释框` : ""}` : `${graph.nodes.length} nodes · ${graph.wires.length} wires${commentGroups.length ? ` · ${commentGroups.length} comment box(es)` : ""}`}</span>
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
              <span className="bp-overlay__sel">{language === "zh-CN" ? `已选 ${selectedIds.length} 个` : `${selectedIds.length} selected`}</span>
            ) : selectedNodeId && (
              <span className="bp-overlay__sel">
                {getReadableNodeTitle(nodeById.get(selectedNodeId) ?? {kind: selectedNodeId}, specByKind.get(nodeById.get(selectedNodeId)?.kind ?? ""), language)}
              </span>
            )}
            <span className="bp-overlay__dim">{t(language, "bp.shortcuts")}</span>
          </div>

          <div className="bp-overlay bp-overlay--br">
            <button
              type="button"
              className="bp-zoom-btn"
              onClick={() => {
                const rect = containerRef.current?.getBoundingClientRect();
                const z0 = zoomRef.current, z1 = Math.max(zoomFloorRef.current, z0 * 0.85);
                if (!rect || z0 <= 0) { commitViewport(panRef.current, z1); return; }
                const cx = rect.width / 2, cy = rect.height / 2, p = panRef.current;
                commitViewport({ x: cx - ((cx - p.x) / z0) * z1, y: cy - ((cy - p.y) / z0) * z1 }, z1);
              }}
              aria-label={t(language, "bp.zoomOut")}
            >
              <Minus size={13} />
            </button>
            <button
              type="button"
              className="bp-zoom-btn bp-zoom-btn--label"
              onClick={fitView}
              title={t(language, "bp.fitHint")}
            >
              <Maximize size={12} /> {zoom < 0.01 ? (zoom * 100).toFixed(2) : zoom < 0.10 ? (zoom * 100).toFixed(1) : Math.round(zoom * 100)}%
            </button>
            <button
              type="button"
              className="bp-zoom-btn"
              onClick={() => {
                const rect = containerRef.current?.getBoundingClientRect();
                const z0 = zoomRef.current, z1 = Math.min(2.6, z0 * 1.18);
                if (!rect || z0 <= 0) { commitViewport(panRef.current, z1); return; }
                const cx = rect.width / 2, cy = rect.height / 2, p = panRef.current;
                commitViewport({ x: cx - ((cx - p.x) / z0) * z1, y: cy - ((cy - p.y) / z0) * z1 }, z1);
              }}
              aria-label={t(language, "bp.zoomIn")}
            >
              <ZoomIn size={13} />
            </button>
            <button
              type="button"
              className="bp-zoom-btn bp-zoom-btn--fit"
              onClick={fitView}
              title={t(language, "bp.fitAria")}
              aria-label={t(language, "bp.fitAria")}
            >
              <Maximize size={12} /> {t(language, "bp.fitShort")}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
