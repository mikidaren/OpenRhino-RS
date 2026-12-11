import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  Copy,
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
  "FreeCAD",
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
  FreeCAD: "#c2410c",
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
  FreeCAD: "linear-gradient(90deg,#c2410c 0%,#9a3412 62%,#431407 100%)",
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

const LIST_TYPES: PinType[] = ["FloatList", "CurveList", "GeometryList"];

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

function isConnectedInput(graph: BlueprintGraph, nodeId: string, pinId: string): boolean {
  return graph.wires.some((w) => w.to_node === nodeId && w.to_pin === pinId);
}

function isConnectedOutput(graph: BlueprintGraph, nodeId: string, pinId: string): boolean {
  return graph.wires.some((w) => w.from_node === nodeId && w.from_pin === pinId);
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
  graph: BlueprintGraph,
): number {
  if (!spec) return HEADER_H + BODY_PAD_TOP + 44 + BODY_PAD_TOP;
  const inputSum = spec.inputs.reduce(
    (s, p) => s + inputRowHeight(node, p, isConnectedInput(graph, node.id, p.id)),
    0,
  );
  const sliderExtra = hasSliderBody(node) ? SLIDER_BODY_H : 0;
  const outputSum = spec.outputs.length * ROW_LINE_H;
  return HEADER_H + BODY_PAD_TOP + Math.max(inputSum + sliderExtra, outputSum, 26) + BODY_PAD_TOP;
}

function inputAnchor(
  graph: BlueprintGraph,
  spec: NodeSpec | undefined,
  node: NodeInstance,
  pinId: string,
): { x: number; y: number } {
  let y = node.position[1] + HEADER_H + BODY_PAD_TOP + 11;
  if (spec) {
    for (const p of spec.inputs) {
      if (p.id === pinId) break;
      y += inputRowHeight(node, p, isConnectedInput(graph, node.id, p.id));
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
    y: node.position[1] + HEADER_H + BODY_PAD_TOP + Math.max(0, idx) * ROW_LINE_H + 11,
  };
}

function bezierPath(x1: number, y1: number, x2: number, y2: number): string {
  const dx = Math.max(48, Math.abs(x2 - x1) * 0.45);
  return `M ${x1} ${y1} C ${x1 + dx} ${y1}, ${x2 - dx} ${y2}, ${x2} ${y2}`;
}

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

function isEditableTarget(e: KeyboardEvent): boolean {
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
function clampMenuPosition(
  x: number,
  y: number,
  containerW: number,
  containerH: number,
): { x: number; y: number } {
  const margin = 12;
  const menuW = 342;
  const menuH = 430;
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
 * it). Valid keystrokes commit live, so the geometry updates as you type;
 * Enter and blur finalise, Escape discards. Pointer/mouse/key events never
 * bubble, so canvas pan, node delete and global shortcuts cannot hijack
 * typing.
 */
function NumericDraftInput({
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
      inputMode="decimal"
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
        commitDraft(raw);
      }}
      onKeyDown={(e) => {
        // Never let Delete/Backspace/Enter/arrows reach the canvas shortcuts.
        e.stopPropagation();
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
          step(e.key === "ArrowUp" ? delta : -delta);
        }
      }}
      onBlur={(e) => {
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
  onReset?: () => void;
}) {
  const dragRef = useRef<{ x: number; v: number; step: number; lo: number; hi: number } | null>(
    null,
  );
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
      onDoubleClick={(e) => {
        e.stopPropagation();
        onReset?.();
      }}
      onKeyDown={(e) => {
        e.stopPropagation();
        if (e.key === "ArrowLeft" || e.key === "ArrowDown") {
          e.preventDefault();
          onChange(resolve(value - stepBase, lo, hi));
        } else if (e.key === "ArrowRight" || e.key === "ArrowUp") {
          e.preventDefault();
          onChange(resolve(value + stepBase, lo, hi));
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
  onGraphChange: (graph: BlueprintGraph) => void;
  onCompile: () => void | Promise<void>;
  compiling?: boolean;
  autoEval: boolean;
  onAutoEvalChange: (v: boolean) => void;
  onPresetSelect?: (preset: BlueprintGraph) => void;
  language?: "en" | "zh-CN";
}

type DragState =
  | { kind: "pan"; startX: number; startY: number; panX: number; panY: number; button: number; moved: boolean }
  | { kind: "node"; id: string; startX: number; startY: number; orig: [number, number] }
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
  const [pan, setPan] = useState({ x: 42, y: 34 });
  const [zoom, setZoom] = useState(0.92);
  const [internalSelected, setInternalSelected] = useState<string | null>(null);
  const [wireDrag, setWireDrag] = useState<Extract<DragState, { kind: "wire" }> | null>(null);
  const [hoverPin, setHoverPin] = useState<{ node: string; pin: string } | null>(null);
  const [hoverWire, setHoverWire] = useState<string | null>(null);
  const [menu, setMenu] = useState<MenuState | null>(null);
  const [menuSearch, setMenuSearch] = useState("");
  const [menuCategory, setMenuCategory] = useState<NodeCategory | "All">("All");

  const selectedNodeId =
    props.selectedNodeId !== undefined ? props.selectedNodeId : internalSelected;
  const setSelected = useCallback(
    (id: string | null) => {
      setInternalSelected(id);
      props.onSelectedNodeChange?.(id);
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [props.onSelectedNodeChange],
  );

  const dragRef = useRef<DragState | null>(null);
  const graphRef = useRef(graph);
  graphRef.current = graph;
  const panRef = useRef(pan);
  panRef.current = pan;
  const zoomRef = useRef(zoom);
  zoomRef.current = zoom;
  const onGraphChangeRef = useRef(onGraphChange);
  onGraphChangeRef.current = onGraphChange;
  const selectedNodeIdRef = useRef(selectedNodeId);
  selectedNodeIdRef.current = selectedNodeId;

  /* Undo/redo history: snapshots of the graph before each change burst. */
  const [history, setHistory] = useState<BlueprintHistoryState>(() => createBlueprintHistory());
  const historyRef = useRef(history);
  historyRef.current = history;
  const applyingHistoryRef = useRef(false);
  const lastGraphRef = useRef(graph);
  const lastHistoryPushAtRef = useRef(0);

  const undoBlueprint = useCallback(() => {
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
  }, [setSelected]);

  const redoBlueprint = useCallback(() => {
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
  }, [setSelected]);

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

  const specByKind = useMemo(() => {
    const m = new Map<string, NodeSpec>();
    catalog.forEach((s) => m.set(s.kind, s));
    return m;
  }, [catalog]);

  const specByKindRef = useRef(specByKind);
  specByKindRef.current = specByKind;

  const errorNodeIds = useMemo(() => {
    const s = new Set<string>();
    (result?.diagnostics ?? []).forEach((d) => {
      if (d.node_id) s.add(d.node_id);
    });
    return s;
  }, [result]);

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
      const np = { x: 42, y: 34 };
      panRef.current = np;
      zoomRef.current = 0.92;
      setPan(np);
      setZoom(0.92);
      return;
    }
    const rect = container.getBoundingClientRect();
    const cw = rect.width;
    const ch = rect.height;
    if (!Number.isFinite(cw) || !Number.isFinite(ch) || cw <= 0 || ch <= 0) return;
    let minX = Infinity;
    let minY = Infinity;
    let maxX = -Infinity;
    let maxY = -Infinity;
    for (const n of g.nodes) {
      minX = Math.min(minX, n.position[0]);
      minY = Math.min(minY, n.position[1]);
      maxX = Math.max(maxX, n.position[0] + NODE_WIDTH);
      maxY = Math.max(
        maxY,
        n.position[1] + nodeHeight(specByKindRef.current.get(n.kind), n, g),
      );
    }
    if (![minX, minY, maxX, maxY].every(Number.isFinite)) return;
    const bw = Math.max(1, maxX - minX);
    const bh = Math.max(1, maxY - minY);
    const pad = 40;
    const availW = Math.max(1, cw - pad * 2);
    const availH = Math.max(1, ch - pad * 2);
    const nextZoom = Math.min(1.05, Math.max(0.45, Math.min(availW / bw, availH / bh)));
    const nextPan = {
      x: pad + (availW - bw * nextZoom) / 2 - minX * nextZoom,
      y: pad + (availH - bh * nextZoom) / 2 - minY * nextZoom,
    };
    zoomRef.current = nextZoom;
    panRef.current = nextPan;
    setZoom(nextZoom);
    setPan(nextPan);
  }, []);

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
  }, [graph]);

  const updateNodeParam = useCallback((nodeId: string, pinId: string, value: PinValue) => {
    const g = graphRef.current;
    const next: BlueprintGraph = {
      ...g,
      nodes: g.nodes.map((n) =>
        n.id === nodeId ? { ...n, params: { ...n.params, [pinId]: value } } : n,
      ),
    };
    onGraphChangeRef.current(next);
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
      if (!pinsCompatible(fromType, toType)) return;
      const g = graphRef.current;
      if (g.wires.some((w) => w.from_node === fromNode && w.from_pin === fromPin && w.to_node === toNode && w.to_pin === toPin)) {
        return;
      }
      const isList = LIST_TYPES.includes(toType);
      const wires = g.wires.filter((w) => {
        if (isList) return true;
        // single-data (and Exec) inputs: replace existing incoming wire
        return !(w.to_node === toNode && w.to_pin === toPin);
      });
      const wire: Wire = {
        id: uid("wire"),
        from_node: fromNode,
        from_pin: fromPin,
        to_node: toNode,
        to_pin: toPin,
      };
      onGraphChangeRef.current({ ...g, wires: [...wires, wire] });
    },
    [],
  );

  /* ---------------- window pointer handling ---------------- */
  useEffect(() => {
    const pinFromPoint = (x: number, y: number) => {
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
        setPan({ x: drag.panX + dx, y: drag.panY + dy });
      } else if (drag.kind === "node") {
        const dx = (e.clientX - drag.startX) / zoomRef.current;
        const dy = (e.clientY - drag.startY) / zoomRef.current;
        const g = graphRef.current;
        onGraphChangeRef.current({
          ...g,
          nodes: g.nodes.map((n) =>
            n.id === drag.id
              ? { ...n, position: [drag.orig[0] + dx, drag.orig[1] + dy] as [number, number] }
              : n,
          ),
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
        const compat =
          hit &&
          hit.direction !== drag.fromDirection &&
          !(hit.nodeId === drag.fromNode && hit.pinId === drag.fromPin) &&
          pinsCompatible(drag.fromType, hit.pinType);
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
          );
          setMenu({ x: pos.x, y: pos.y, wx, wy });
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
  }, [createWire]);

  /* ---------------- wheel zoom (around cursor) ---------------- */
  useEffect(() => {
    const el = containerRef.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      e.preventDefault();
      const rect = el.getBoundingClientRect();
      const mx = e.clientX - rect.left;
      const my = e.clientY - rect.top;
      const p = panRef.current;
      const z0 = zoomRef.current;
      const wx = (mx - p.x) / z0;
      const wy = (my - p.y) / z0;
      const factor = Math.exp(-e.deltaY * 0.0012);
      const z1 = Math.min(2.6, Math.max(0.22, z0 * factor));
      zoomRef.current = z1;
      const np = { x: mx - wx * z1, y: my - wy * z1 };
      panRef.current = np;
      setZoom(z1);
      setPan(np);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    return () => el.removeEventListener("wheel", onWheel);
  }, []);

  /* ---------------- keyboard ---------------- */
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        setMenu(null);
        dragRef.current = null;
        setWireDrag(null);
        setHoverPin(null);
        return;
      }
      if ((e.key === "Delete" || e.key === "Backspace") && selectedNodeId && !isEditableTarget(e)) {
        e.preventDefault();
        deleteNode(selectedNodeId);
        return;
      }
      /* Undo / redo / duplicate — never hijack typing in a field. */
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
        }
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [selectedNodeId, deleteNode, undoBlueprint, redoBlueprint, duplicateNode]);

  /* ---------------- pointer starters ---------------- */
  const startNodeDrag = (e: React.PointerEvent, node: NodeInstance) => {
    if (e.button !== 0) return;
    e.stopPropagation();
    e.preventDefault();
    setSelected(node.id);
    dragRef.current = {
      kind: "node",
      id: node.id,
      startX: e.clientX,
      startY: e.clientY,
      orig: [node.position[0], node.position[1]],
    };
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
    if (menu) setMenu(null);
    const target = e.target as HTMLElement;
    const onNode = target.closest(".bp-node");
    const onMenuEl = target.closest(".bp-menu");
    if (onMenuEl) return;
    if (e.button === 1 || e.button === 2 || !onNode) {
      if (e.button === 0 && onNode) return;
      dragRef.current = {
        kind: "pan",
        startX: e.clientX,
        startY: e.clientY,
        panX: pan.x,
        panY: pan.y,
        button: e.button,
        moved: false,
      };
      if (e.button !== 0) e.preventDefault();
      if (e.button === 0) setSelected(null);
    }
  };

  const onCanvasContextMenu = (e: React.MouseEvent<HTMLDivElement>) => {
    // Suppress the native menu. The UE-style menu opens on pointerup
    // of an unmoved right-click (see window pointerup handler), so that
    // right-dragging to pan does not also pop the menu open.
    e.preventDefault();
  };

  const openAddNodeMenu = () => {
    const rect = containerRef.current?.getBoundingClientRect();
    const cx = rect ? rect.width / 2 : 320;
    const cy = rect ? rect.height / 2 : 200;
    const wx = (cx - pan.x) / zoom;
    const wy = (cy - pan.y) / zoom;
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

  const autoLayout = () => {
    const g = graphRef.current;
    const depth = new Map<string, number>();
    g.nodes.forEach((n) => depth.set(n.id, 0));
    for (let iter = 0; iter < Math.max(1, g.nodes.length); iter++) {
      let changed = false;
      g.wires.forEach((w) => {
        const from = depth.get(w.from_node) ?? 0;
        const cur = depth.get(w.to_node) ?? 0;
        if (from + 1 > cur && depth.has(w.to_node)) {
          depth.set(w.to_node, from + 1);
          changed = true;
        }
      });
      if (!changed) break;
    }
    const byDepth = new Map<number, NodeInstance[]>();
    g.nodes.forEach((n) => {
      const d = depth.get(n.id) ?? 0;
      const arr = byDepth.get(d) ?? [];
      arr.push(n);
      byDepth.set(d, arr);
    });
    const positions = new Map<string, [number, number]>();
    Array.from(byDepth.entries())
      .sort((a, b) => a[0] - b[0])
      .forEach(([d, nodes]) => {
        const sorted = [...nodes].sort((a, b) => a.position[1] - b.position[1]);
        let y = 36;
        sorted.forEach((n) => {
          positions.set(n.id, [48 + d * (NODE_WIDTH + 64), y]);
          y += nodeHeight(specByKind.get(n.kind), n, g) + 30;
        });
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

  /* ---------------- pin rendering ---------------- */
  const renderPin = (node: NodeInstance, pin: PinDef, direction: "Input" | "Output") => {
    const connected =
      direction === "Input"
        ? isConnectedInput(graph, node.id, pin.id)
        : isConnectedOutput(graph, node.id, pin.id);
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
    const commit = (raw: number) => {
      const clamped = Math.min(max, Math.max(min, raw));
      updateNodeParam(
        node.id,
        "value",
        isInt
          ? { kind: "Int", value: Math.round(clamped) }
          : { kind: "Float", value: clamped },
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
          onChange={commit}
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

  const renderControl = (node: NodeInstance, pin: PinDef) => {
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
  const { menuGroups, menuCategoryCounts, menuMatchTotal } = useMemo(() => {
    const q = menuSearch.trim().toLowerCase();
    const matchesSearch = (s: NodeSpec) =>
      !q ||
      s.title.toLowerCase().includes(q) ||
      s.kind.toLowerCase().includes(q) ||
      s.description.toLowerCase().includes(q) ||
      s.category.toLowerCase().includes(q);
    const searchMatches = catalog.filter(matchesSearch);
    const counts = new Map<NodeCategory, number>(CATEGORY_ORDER.map((cat) => [cat, 0]));
    searchMatches.forEach((s) => counts.set(s.category, (counts.get(s.category) ?? 0) + 1));
    const groups = CATEGORY_ORDER.filter(
      (cat) => menuCategory === "All" || cat === menuCategory,
    )
      .map((cat) => ({
        cat,
        specs: searchMatches.filter((s) => s.category === cat),
      }))
      .filter((g) => g.specs.length > 0);
    return { menuGroups: groups, menuCategoryCounts: counts, menuMatchTotal: searchMatches.length };
  }, [catalog, menuSearch, menuCategory]);

  const minor = 24 * zoom;
  const bgStyle: React.CSSProperties = {
    backgroundImage: [
      "radial-gradient(circle, rgba(255,255,255,0.07) 1px, transparent 1.4px)",
      "linear-gradient(to right, rgba(255,255,255,0.045) 1px, transparent 1px)",
      "linear-gradient(to bottom, rgba(255,255,255,0.045) 1px, transparent 1px)",
      "linear-gradient(to right, rgba(255,255,255,0.10) 1px, transparent 1px)",
      "linear-gradient(to bottom, rgba(255,255,255,0.10) 1px, transparent 1px)",
    ].join(","),
    backgroundSize: `${minor}px ${minor}px, ${minor}px ${minor}px, ${minor}px ${minor}px, ${minor * 5}px ${minor * 5}px, ${minor * 5}px ${minor * 5}px`,
    backgroundPosition: `${pan.x}px ${pan.y}px`,
  };

  return (
    <div className="bp-root">
      {/* ---------- Toolbar ---------- */}
      <div className="bp-toolbar">
        <button
          type="button"
          className="bp-btn bp-btn--compile"
          onClick={() => void onCompile()}
          disabled={compiling}
          title="Compile / Build blueprint (Ctrl+B)"
        >
          {compiling ? <Hammer size={14} className="spin" /> : <Play size={14} />}
          {compiling ? t(language, "blueprint.building", "Building…") : t(language, "blueprint.build", "Compile")}
        </button>

        <button
          type="button"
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

        <button
          type="button"
          className="bp-btn"
          onClick={undoBlueprint}
          disabled={history.past.length === 0}
          title="Undo (Ctrl+Z)"
          aria-label="Undo"
        >
          <Undo2 size={14} />
        </button>
        <button
          type="button"
          className="bp-btn"
          onClick={redoBlueprint}
          disabled={history.future.length === 0}
          title="Redo (Ctrl+Y)"
          aria-label="Redo"
        >
          <Redo2 size={14} />
        </button>
        <button
          type="button"
          className="bp-btn"
          onClick={() => duplicateNode()}
          disabled={!selectedNodeId}
          title="Duplicate selected node (Ctrl+D)"
          aria-label="Duplicate node"
        >
          <Copy size={14} />
        </button>

        <span className="bp-toolbar__spacer" />

        <button type="button" className="bp-btn" onClick={openAddNodeMenu} title="Add a node (or right-click the canvas)">
          <Plus size={14} /> {t(language, "blueprint.addNode", "Add Node")}
        </button>
        <button type="button" className="bp-btn" onClick={autoLayout} title="Arrange nodes left-to-right by wire depth">
          <LayoutGrid size={14} /> {t(language, "bp.autoLayout", "Auto-Layout")}
        </button>
        <button type="button" className="bp-btn" onClick={saveJson} title="Download graph as .orbp JSON">
          <Save size={14} /> {t(language, "blueprint.export", "Save .orbp")}
        </button>
      </div>

      {/* ---------- Canvas ---------- */}
      <div
        className="bp-canvas"
        ref={containerRef}
        style={bgStyle}
        onPointerDown={onCanvasPointerDown}
        onContextMenu={onCanvasContextMenu}
      >
        <div
          className="bp-world"
          style={{ transform: `translate(${pan.x}px, ${pan.y}px) scale(${zoom})` }}
        >
          <svg className="bp-wires" aria-hidden="true">
            {graph.wires.map((w) => {
              const fromNode = graph.nodes.find((n) => n.id === w.from_node);
              const toNode = graph.nodes.find((n) => n.id === w.to_node);
              if (!fromNode || !toNode) return null;
              const fromSpec = specByKind.get(fromNode.kind);
              const toSpec = specByKind.get(toNode.kind);
              const a = outputAnchor(fromSpec, fromNode, w.from_pin);
              const b = inputAnchor(graph, toSpec, toNode, w.to_pin);
              const d = bezierPath(a.x, a.y, b.x, b.y);
              const fromPin = fromSpec?.outputs.find((p) => p.id === w.from_pin);
              const pType: PinType = fromPin?.pin_type ?? "Geometry";
              const color = PIN_COLORS[pType];
              const isExec = pType === "Exec";
              const isHover = hoverWire === w.id;
              return (
                <g key={w.id}>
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
                      strokeWidth: isExec ? (isHover ? 5 : 3.5) : isHover ? 4.5 : 3,
                      opacity: isHover ? 1 : 0.92,
                      strokeDasharray: LIST_TYPES.includes(pType) ? "7 4" : undefined,
                    }}
                  />
                </g>
              );
            })}

            {wireDrag && (() => {
              const node = graph.nodes.find((n) => n.id === wireDrag.fromNode);
              if (!node) return null;
              const spec = specByKind.get(node.kind);
              const a =
                wireDrag.fromDirection === "Output"
                  ? outputAnchor(spec, node, wireDrag.fromPin)
                  : inputAnchor(graph, spec, node, wireDrag.fromPin);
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
            const spec = specByKind.get(node.kind);
            const isSelected = node.id === selectedNodeId;
            const hasError = errorNodeIds.has(node.id);
            return (
              <div
                key={node.id}
                className={`bp-node${isSelected ? " is-selected" : ""}${hasError ? " is-error" : ""}`}
                style={{ left: node.position[0], top: node.position[1], width: NODE_WIDTH }}
                onPointerDown={() => setSelected(node.id)}
              >
                <div
                  className="bp-node__header"
                  style={{ background: spec ? CATEGORY_GRADIENTS[spec.category] : "#3a4654" }}
                  title={`${node.kind}${spec ? ` — ${spec.description}` : ""}`}
                  onPointerDown={(e) => startNodeDrag(e, node)}
                >
                  <span className="bp-node__title">{node.label || spec?.title || node.kind}</span>
                  {spec?.is_pure && <span className="bp-node__badge">PURE</span>}
                  {!spec?.is_pure && spec && <span className="bp-node__badge bp-node__badge--exec">EXEC</span>}
                  {hasError && <span className="bp-node__badge bp-node__badge--err">ERR</span>}
                </div>

                <div className="bp-node__body">
                  {!spec && <div className="bp-node__unknown">Unknown kind “{node.kind}”</div>}
                  <div className="bp-node__cols">
                    <div className="bp-node__inputs">
                      {hasSliderBody(node) && renderSliderBody(node)}
                      {(spec?.inputs ?? []).map((pin) => {
                        const connected = isConnectedInput(graph, node.id, pin.id);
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
              <span>Right-click the canvas or press “+ Add Node”, then drag from a coloured output pin to an input pin to wire it.</span>
            </div>
          )}
        </div>

        {/* ---------- Context menu ---------- */}
        {menu && (
          <div
            className="bp-menu"
            style={{
              left: menu.x,
              top: menu.y,
              maxWidth: "calc(100% - 24px)",
              maxHeight: "calc(100% - 24px)",
            }}
            onPointerDown={(e) => e.stopPropagation()}
            onContextMenu={(e) => e.preventDefault()}
          >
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
                <div key={group.cat} className="bp-menu__group">
                  <div className="bp-menu__group-title" style={{ background: CATEGORY_GRADIENTS[group.cat] }}>
                    {group.cat}
                  </div>
                  {group.specs.map((spec) => (
                    <button
                      key={spec.kind}
                      type="button"
                      className="bp-menu__item"
                      onClick={() => spawnNode(spec, menu.wx, menu.wy)}
                      title={spec.description}
                    >
                      <span className="bp-menu__item-title">{spec.title}</span>
                      <span className="bp-menu__item-kind">{spec.kind}</span>
                      {spec.is_pure && <span className="bp-menu__item-pure">pure</span>}
                    </button>
                  ))}
                </div>
              ))}
            </div>
          </div>
        )}

        {/* ---------- Overlay chips ---------- */}
        <div className="bp-footer">
          <div
            className="bp-overlay bp-overlay--bl"
            title={`${graph.nodes.length} nodes · ${graph.wires.length} wires · Del: remove · Click wire: cut`}
          >
            <span className="bp-overlay__stats">{graph.nodes.length} nodes · {graph.wires.length} wires</span>
            {selectedNodeId && (
              <span className="bp-overlay__sel">
                {graph.nodes.find((n) => n.id === selectedNodeId)?.kind ?? selectedNodeId}
              </span>
            )}
            <span className="bp-overlay__dim">Del: remove · Click wire: cut</span>
          </div>

          <div className="bp-overlay bp-overlay--br">
            <button
              type="button"
              className="bp-zoom-btn"
              onClick={() => setZoom((z) => Math.max(0.22, z * 0.85))}
              aria-label="Zoom out"
            >
              <Minus size={13} />
            </button>
            <button
              type="button"
              className="bp-zoom-btn bp-zoom-btn--label"
              onClick={fitView}
              title="Fit whole graph in view"
            >
              <Maximize size={12} /> {Math.round(zoom * 100)}%
            </button>
            <button
              type="button"
              className="bp-zoom-btn"
              onClick={() => setZoom((z) => Math.min(2.6, z * 1.18))}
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
