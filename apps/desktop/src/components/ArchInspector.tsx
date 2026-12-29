// Rhino-style Properties panel (Right Dock) with an opt-in BIM mode.
//
// - Sub-Object Face/Edge card (gold accent, appears automatically when a
//   Ctrl+Shift sub-object is selected): face area, normal, PushPull distance
//   with Extrude / Extend / Inset / Delete one-click edits.
// - Default (BIM mode OFF): a clean generic Object Properties panel with
//   Name, Layer, Object Type, Dimensions & Bounds, Materials & PBR and Quick
//   Actions. No BIM category, floors, marks or schedule.
// - Opt-in BIM mode ON: reveals BIM Category, custom Levels (with an inline
//   "+ Add Level" button), Mark, comments and the Building Schedule.

import { lockFacePlane } from "../rhino/facePlane";
import { scheduleVolume, volumeDisplay } from "./scheduleVolume";
import type { SubDCage } from "../core/geometry/subd";
import { useEffect, useMemo, useRef, useState } from "react";
import type { CSSProperties, KeyboardEvent, ReactNode } from "react";
import {
  ArrowUpDown,
  Box,
  Building2,
  ChevronDown,
  ChevronRight,
  ClipboardList,
  Copy,
  Crosshair,
  Eye,
  FlipHorizontal2,
  Layers,
  Lock,
  Move,
  Plus,
  RotateCw,
  Trash2,
  X,
} from "lucide-react";
import { computeMeshStats } from "../api/bridge";
import {
  ARCH_CATEGORIES,
  ARCH_MATERIALS,
  BIM_MODE_EVENT,
  defaultArchProps,
  getArchMaterial,
  loadBimMode,
  saveBimMode,
  unitScaleLabel,
} from "../rhino/arch";
import type {
  ArchCategory,
  ArchLevelDef,
  ArchObjectProps,
  RhinoUnitSystem,
  SubObjectSelection,
  TriMeshData,
} from "../types/blueprint";
import { t } from "../i18n/index";
import type { AppLanguage } from "../i18n/index";

import {ExactInspectorMassV2} from "./ExactInspectorMassV2";
import type {InspectExactMass,InspectorPickV2} from "../app/inspectorMassV2";

export interface ArchInspectorProps {
  section?: "materials";
  subdCages?: ReadonlyMap<string,SubDCage>;
  selectedMeshes: TriMeshData[];
  allMeshes: TriMeshData[];
  subObject: SubObjectSelection | null;
  allowFacePolyline?: boolean;
  archPropsMap: Record<string, ArchObjectProps>;
  levels: import("../types/blueprint").ArchLevelDef[];
  layers: { name: string; color: string; visible: boolean; locked: boolean }[];
  units: RhinoUnitSystem;
  onDefinitionAppearance?: (id:string, materialId:ArchObjectProps["materialId"],
    presetId:ArchObjectProps["materialId"]) => void;
  canUpdateArchProps?: (meshIds: readonly string[]) => boolean;
  onUpdateArchProps: (meshIds: string[], patch: Partial<ArchObjectProps>) => void;
  onUpdateMeshPbr?: (meshId: string, patch: { color?: [number, number, number]; opacity?: number; roughness?: number; metalness?: number }) => void;
  onRenameMesh: (meshId: string, name: string) => void;
  onResizeMesh: (meshId: string, dims: { width?: number; depth?: number; height?: number; baseElevation?: number }) => void;
  onAssignLayer: (meshIds: string[], layer: string) => void;
  onSubObjectPushPull: (distance: number, extrudeWalls: boolean) => void;
  onSubObjectInset: (ratio: number) => void;
  onSubObjectDelete: () => void;
  onClearSubObject: () => void;
  onRunCommand: (cmd: string) => void;
  language?: AppLanguage;
  /** Currently selected Group summary (optional; null/undefined hides the card). */
  selectedGroup?: { name: string; memberCount: number } | null;
  /** Currently selected Block summary (optional; null/undefined hides the card). */
  selectedBlock?: { name: string; instanceId: string; instanceCount: number; memberCount: number } | null;
  /** Read-only kernel properties are requested only for a minted whole-body pick. */
  inspectExactMass?: InspectExactMass;
  bim?:import("../bim/Tree").BimProps;
  bimTree?:(enabled:boolean)=>React.ReactNode;
  nativeQuantityPanel?: React.ReactNode;
  exactV2Selection?: {
    intent: "body" | "subObject";
    pick: InspectorPickV2;
  } | null;
  exactV2MultiSelection?: ExactV2MultiSelection | null;
  /** Active Group/Block edit context (optional; shows the edit banner). */
  groupEditCtx?:
    | { kind: "group"; name: string; memberIds: string[] }
    | { kind: "block"; instanceId: string; blockName: string; memberIds: string[] }
    | null;
  onEnterGroupEdit?: () => void;
  onExitGroupEdit?: () => void;
}

/* ------------------------------- styles ------------------------------- */

const S = {
  root: {
    display: "flex", flexDirection: "column", gap: "10px", overflowY: "auto",
    padding: "10px", color: "#d7dee8", fontSize: "var(--ui-fs-body, 12px)",
    fontFamily: "'Segoe UI', Inter, system-ui, sans-serif",
  } as CSSProperties,
  bimBar: {
    display: "flex", alignItems: "center", gap: "8px",
    background: "#1b212b", border: "1px solid #2b333f", borderRadius: "8px",
    padding: "7px 10px",
  } as CSSProperties,
  switchTrack: {
    width: "36px", height: "20px", borderRadius: "999px", border: "1px solid #3a4452",
    position: "relative", cursor: "pointer", padding: 0, flexShrink: 0,
    transition: "background 0.12s ease",
  } as CSSProperties,
  switchThumb: {
    position: "absolute", top: "2px", width: "14px", height: "14px",
    borderRadius: "50%", background: "#ffffff", transition: "left 0.12s ease",
  } as CSSProperties,
  section: {
    background: "#1b212b", border: "1px solid #2b333f", borderRadius: "8px", overflow: "hidden",
  } as CSSProperties,
  sectionHead: {
    display: "flex", alignItems: "center", gap: "6px", width: "100%", cursor: "pointer",
    background: "#202834", border: "none", borderBottom: "1px solid #2b333f",
    color: "#c9d3e0", padding: "8px 10px", fontSize: "12px", fontWeight: 700,
    letterSpacing: "0.04em", textTransform: "uppercase" as const, textAlign: "left" as const,
  } as CSSProperties,
  sectionBody: { padding: "10px 12px 12px" } as CSSProperties,
  subCard: {
    background: "#221c10", border: "1px solid #8a6a1f", borderRadius: "8px",
    boxShadow: "0 0 0 1px rgba(255,176,32,0.25), 0 6px 18px rgba(0,0,0,0.35)",
    padding: "10px 12px 12px",
  } as CSSProperties,
  field: { marginBottom: "8px" } as CSSProperties,
  fieldLabel: {
    display: "block", color: "#8fa0b5", fontSize: "11px", fontWeight: 700,
    letterSpacing: "0.05em", textTransform: "uppercase" as const, marginBottom: "4px",
  } as CSSProperties,
  input: {
    width: "100%", boxSizing: "border-box" as const, background: "#0f141b",
    border: "1px solid #39434f", borderRadius: "6px", color: "#e6edf5",
    padding: "6px 8px", fontSize: "13px", outline: "none",
  } as CSSProperties,
  select: {
    width: "100%", boxSizing: "border-box" as const, background: "#0f141b",
    border: "1px solid #39434f", borderRadius: "6px", color: "#e6edf5",
    padding: "6px 8px", fontSize: "13px", outline: "none",
  } as CSSProperties,
  hint: { color: "#7e8b9d", fontSize: "12px", lineHeight: 1.45 } as CSSProperties,
  btn: {
    display: "inline-flex", alignItems: "center", justifyContent: "center", gap: "5px",
    cursor: "pointer", background: "#232b36", border: "1px solid #3a4452", color: "#d7dee8",
    borderRadius: "7px", padding: "6px 9px", fontSize: "12px",
  } as CSSProperties,
  btnGold: {
    display: "inline-flex", alignItems: "center", justifyContent: "center", gap: "5px",
    cursor: "pointer", background: "#8a5a00", border: "1px solid #ffb020", color: "#fff6e0",
    borderRadius: "7px", padding: "6px 9px", fontSize: "12px", fontWeight: 600,
  } as CSSProperties,
  statRow: {
    display: "flex", justifyContent: "space-between", alignItems: "baseline",
    padding: "4px 0", borderBottom: "1px solid #232b36",
  } as CSSProperties,
  table: {
    width: "100%", boxSizing: "border-box" as const, tableLayout: "fixed" as const,
    borderCollapse: "collapse" as const, fontSize: "10px",
  } as CSSProperties,
  th: {
    textAlign: "left" as const, color: "#8fa0b5", fontWeight: 700, padding: "3px 4px",
    fontSize: "10px", boxSizing: "border-box" as const, overflowWrap: "anywhere" as const,
    borderBottom: "1px solid #2b333f",
  } as CSSProperties,
  td: {
    padding: "3px 4px", fontSize: "10px", boxSizing: "border-box" as const,
    overflowWrap: "anywhere" as const, borderBottom: "1px solid #232b36", color: "#c9d3e0",
  } as CSSProperties,
};

/* ------------------------------ helpers ------------------------------- */

function fmt(n: number, digits: number = 2): string {
  return Number.isFinite(n) ? n.toFixed(digits) : "—";
}

function clamp255(v: number): number {
  return Math.max(0, Math.min(255, Math.round(v)));
}

/** `TriMeshData.color` tuple (0–255 ints or 0–1 floats) → `#rrggbb`. */
function rgbTupleToHex(color: readonly [number, number, number]): string {
  const max = Math.max(color[0], color[1], color[2], 0.0001);
  const scale = max > 1.001 ? 1 : 255;
  const channel = (v: number): string => clamp255(v * scale).toString(16).padStart(2, "0");
  return `#${channel(color[0])}${channel(color[1])}${channel(color[2])}`;
}

/** `#rrggbb` → 0–255 RGB tuple for `onUpdateMeshPbr`. */
function hexToRgbTuple(hex: string): [number, number, number] {
  const match = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!match) return [185, 190, 199];
  const n = Number.parseInt(match[1], 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
}

/**
 * Infer the Rhino-ish object type cleanly from the mesh: SubD by name/layer,
 * Curve for wireframe-only geometry, NURBS Solid when the triangle shell is
 * watertight (every edge shared by exactly two faces), Surface otherwise.
 */
function inferObjectType(mesh: TriMeshData | undefined, triangleCount: number): string {
  if (!mesh) return "—";
  const haystack = `${mesh.name} ${mesh.layer}`.toLowerCase();
  if (/(subd|sub-d|细分)/.test(haystack)) return "SubD";
  if (triangleCount === 0) return mesh.edges.length > 0 ? "Curve" : "Empty";
  const spatialKey = (p: [number, number, number]): string =>
    `${Math.round(p[0] * 1e4)},${Math.round(p[1] * 1e4)},${Math.round(p[2] * 1e4)}`;
  const tris: [number, number, number][] = [];
  if (mesh.indices.length >= 3) {
    for (let i = 0; i + 2 < mesh.indices.length; i += 3) {
      tris.push([mesh.indices[i] as number, mesh.indices[i + 1] as number, mesh.indices[i + 2] as number]);
    }
  } else {
    for (let i = 0; i + 2 < mesh.positions.length; i += 3) tris.push([i, i + 1, i + 2]);
  }
  const edgeCounts = new Map<string, number>();
  for (const tri of tris) {
    const pts = tri.map((idx) => mesh.positions[idx]);
    if (pts.some((p) => !p)) continue;
    for (let e = 0; e < 3; e += 1) {
      const a = spatialKey(pts[e] as [number, number, number]);
      const b = spatialKey(pts[(e + 1) % 3] as [number, number, number]);
      const key = a <= b ? `${a}|${b}` : `${b}|${a}`;
      edgeCounts.set(key, (edgeCounts.get(key) ?? 0) + 1);
    }
  }
  if (edgeCounts.size === 0) return "Surface";
  for (const count of edgeCounts.values()) if (count !== 2) return "Surface";
  return "NURBS Solid";
}

/** One-click Architectural PBR presets (Quick Architectural PBR Bar). */
const ARCH_PBR_PRESETS: {
  name: string;
  materialId: ArchObjectProps["materialId"];
  color: [number, number, number];
  opacity: number;
  roughness: number;
  metalness: number;
}[] = [
  { name: "Low-E Glass", materialId: "glass", color: [128, 176, 204], opacity: 0.42, roughness: 0.08, metalness: 0.12 },
  { name: "Brushed Steel", materialId: "default", color: [220, 225, 232], opacity: 1, roughness: 0.24, metalness: 0.72 },
  { name: "Bronze", materialId: "default", color: [138, 104, 64], opacity: 1, roughness: 0.26, metalness: 0.72 },
  { name: "Concrete", materialId: "concrete", color: [196, 193, 186], opacity: 1, roughness: 0.85, metalness: 0 },
  { name: "Terracotta", materialId: "default", color: [174, 92, 62], opacity: 1, roughness: 0.82, metalness: 0 },
  { name: "Ash Wood", materialId: "timber", color: [188, 122, 62], opacity: 1, roughness: 0.45, metalness: 0 },
];

// Let buttons activate and tab normally without repeating viewport commands.
function quickActionKeys(e: KeyboardEvent<HTMLElement>) {
  if (!e.altKey && !e.ctrlKey && !e.metaKey &&
      (e.key === "Tab" || e.key === "Enter" || e.key === " ")) e.stopPropagation();
}

function Section(props: {
  title: string;
  icon?: ReactNode;
  defaultOpen?: boolean;
  badge?: string;
  children: ReactNode;
}) {
  const [open, setOpen] = useState(props.defaultOpen !== false);
  return (
    <section style={S.section}>
      <button type="button" style={S.sectionHead} aria-expanded={open} onClick={() => setOpen((v) => !v)}>
        {open ? <ChevronDown size={14} /> : <ChevronRight size={14} />}
        {props.icon}
        <span style={{ flex: 1 }}>{props.title}</span>
        {props.badge ? (
          <span style={{ background: "#232b36", border: "1px solid #3a4452", borderRadius: "999px", padding: "1px 8px", fontSize: "11px", color: "#9fb0c3" }}>
            {props.badge}
          </span>
        ) : null}
      </button>
      {open ? <div style={S.sectionBody}>{props.children}</div> : null}
    </section>
  );
}

/**
 * Editable dimension in display units; commits (converted back to model
 * units) on blur or Enter, exactly when the parent should resize the mesh.
 */
function DimensionField(props: {
  label: string;
  valueModel: number;
  factor: number;
  suffix: string;
  disabled?: boolean;
  onCommitModel: (modelValue: number) => void;
}) {
  const display = props.valueModel * props.factor;
  const [text, setText] = useState(() => fmt(display));
  const [focused, setFocused] = useState(false);
  const skipBlurCommitRef = useRef(false);
  const dirtyRef = useRef(false);
  const shown = focused ? text : fmt(display);

  const commit = () => {
    const parsed = Number.parseFloat(text.replace(",", "."));
    if (Number.isFinite(parsed) && props.factor !== 0) {
      props.onCommitModel(parsed / props.factor);
    }
  };

  return (
    <label style={S.field}>
      <span style={S.fieldLabel}>{props.label}</span>
      <span style={{ display: "flex", alignItems: "center", gap: "6px" }}>
        <input
          type="text"
          inputMode="decimal"
          value={shown}
          disabled={props.disabled}
          onFocus={(e) => { setFocused(true); dirtyRef.current = false; setText(fmt(display)); e.target.select(); }}
          onBlur={() => {
            setFocused(false);
            if (skipBlurCommitRef.current) {
              skipBlurCommitRef.current = false;
              dirtyRef.current = false;
              return;
            }
            if (!dirtyRef.current) return;
            dirtyRef.current = false;
            commit();
          }}
          onChange={(e) => { dirtyRef.current = true; setText(e.target.value); }}
          onKeyDown={(e) => {
            if (e.nativeEvent.isComposing || e.keyCode === 229) return;
            if (e.key === "Enter") { e.preventDefault(); e.stopPropagation(); skipBlurCommitRef.current = true; if (dirtyRef.current) { dirtyRef.current = false; commit(); } e.currentTarget.blur(); }
            if (e.key === "Escape") { e.preventDefault(); e.stopPropagation(); skipBlurCommitRef.current = true; dirtyRef.current = false; setText(fmt(display)); e.currentTarget.blur(); }
          }}
          style={{ ...S.input, flex: 1 }}
          aria-label={props.label}
        />
        <span style={{ color: "#7e8b9d", fontSize: "12px", minWidth: "22px" }}>{props.suffix}</span>
      </span>
    </label>
  );
}

function SliderField(props: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  disabled?: boolean;
  onChange: (v: number) => void;
}) {
  return (
    <label style={S.field}>
      <span style={S.fieldLabel}>
        {props.label} <span style={{ color: "#5f7089", fontWeight: 400 }}>{fmt(props.value, 2)}</span>
      </span>
      <input
        type="range"
        min={props.min}
        max={props.max}
        step={props.step}
        value={props.value}
        disabled={props.disabled}
        onChange={(e) => props.onChange(Number(e.target.value))}
        style={{ width: "100%", accentColor: "#4da3ff" }}
        aria-label={props.label}
      />
    </label>
  );
}

/* ------------------------------ component ----------------------------- */

function DefinitionPreset({zh,apply}:{zh:boolean;apply:(id:ArchObjectProps["materialId"])=>void}) {
  const [value,setValue] = useState("");
  const preset = ARCH_MATERIALS.find(m=>m.id===value);
  return <span style={{display:"grid",gap:5,marginTop:6}}>
    <select style={{...S.select,minWidth:0}} aria-label={zh?"图块定义预设":"Definition preset"}
      value={value} onChange={e=>setValue(e.target.value)}>
      <option value="">{zh?"另选定义预设…":"Select definition preset…"}</option>
      {ARCH_MATERIALS.map(m=><option key={m.id} value={m.id}>{zh?m.nameZh:m.name}</option>)}
    </select>
    <button type="button" disabled={!preset} style={{...S.btn,whiteSpace:"normal"}}
      onClick={()=>preset && apply(preset.id)}>
      {zh?"预览写入定义外观":"Preview definition finish"}
    </button>
  </span>;
}

export interface ExactV2MultiSelection {
  bodyIds: readonly string[];
  curveIds: readonly string[];
  pointIds: readonly string[];
}

export default function ArchInspector(props: ArchInspectorProps) {
  const {
    selectedMeshes, allMeshes, subObject, archPropsMap, levels, layers, units,
    onUpdateArchProps, onUpdateMeshPbr, onRenameMesh, onResizeMesh, onAssignLayer,
    onSubObjectPushPull, onSubObjectInset, onSubObjectDelete,
    onClearSubObject, onRunCommand, language,
    selectedGroup, selectedBlock, exactV2Selection, exactV2MultiSelection, groupEditCtx, onEnterGroupEdit, onExitGroupEdit,
  } = props;
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const tr = (key: string, fallback?: string): string => t(lang, key, fallback);
  // Whole-body picks may come from a face or an edge. Only sub-object intent
  // makes the hit topology ID part of the displayed selection.
  const exact = exactV2Selection;
  const exactKind = !exact?.pick.bodyId.trim() ? null
    : exact.intent === "body" ? "body" : exact.pick.id.trim() ? exact.pick.kind : null;
  const exactMultiIds = exactV2MultiSelection
    ? [...exactV2MultiSelection.bodyIds, ...exactV2MultiSelection.curveIds, ...exactV2MultiSelection.pointIds]
    : [];
  const exactMultiCount = exactMultiIds.length;
  /** Inline bilingual label for strings that have no i18n key yet. */
  const L = (en: string, zh: string): string => (lang === "zh-CN" ? zh : en);

  const quickSection = useRef<HTMLDivElement>(null);
  const [pushDistance, setPushDistance] = useState("1");
  const [insetPercent, setInsetPercent] = useState("20");
  const [bimMode, setBimMode] = useState<boolean>(() => loadBimMode());
  const [localLevels, setLocalLevels] = useState<ArchLevelDef[]>(levels);

  // Stay in sync with the Options dialog (and any other BIM toggle) via the
  // custom window event, and with the document levels passed by App.tsx.
  useEffect(() => {
    const onBimChanged = () => setBimMode(loadBimMode());
    window.addEventListener(BIM_MODE_EVENT, onBimChanged);
    return () => window.removeEventListener(BIM_MODE_EVENT, onBimChanged);
  }, []);
  useEffect(() => {
    setLocalLevels(levels);
  }, [levels]);

  const toggleBimMode = (enabled: boolean) => {
    setBimMode(enabled);
    saveBimMode(enabled);
  };

  const unitInfo = useMemo(() => unitScaleLabel(units), [units]);
  const factor = unitInfo.toDisplay(1);
  const areaFactor = factor * factor;
  const volFactor = areaFactor * factor;

  const meshIds = useMemo(() => selectedMeshes.map((m) => m.id), [selectedMeshes]);
  const primary = selectedMeshes[0];
  const primaryProps: ArchObjectProps | null = primary
    ? (archPropsMap[primary.id] ?? defaultArchProps(primary))
    : null;

  const primaryStats = useMemo(() => (primary ? computeMeshStats(primary) : null), [primary]);
  const dims = useMemo(() => {
    if (!primaryStats) return null;
    const { min, max } = primaryStats;
    return {
      width: max[0] - min[0],
      depth: max[1] - min[1],
      height: max[2] - min[2],
      baseElevation: min[2],
      footprint: (max[0] - min[0]) * (max[1] - min[1]),
    };
  }, [primaryStats]);

  const material = primaryProps ? getArchMaterial(primaryProps.materialId) : getArchMaterial(undefined);
  const selectedMesh = primary;
  // Live mesh-authored PBR (Rust `TriMesh`) is the display fallback when
  // `archProps` has no custom override yet, so selecting a glass dome
  // shows its true opacity (0.42) / roughness (0.08) / metalness.
  const effectiveColor =
    primaryProps?.customColor ?? (selectedMesh ? rgbTupleToHex(selectedMesh.color) : material.color);
  const effectiveRoughness =
    primaryProps?.customRoughness ??
    selectedMesh?.roughness ??
    (material.id !== "default" ? material.roughness : 0.8);
  const effectiveMetalness = primaryProps?.customMetalness ?? selectedMesh?.metalness ?? material.metalness;
  const effectiveOpacity = primaryProps?.customOpacity ?? selectedMesh?.opacity ?? material.opacity;
  const hasCustomMaterialOverrides = Boolean(
    primaryProps?.customColor !== undefined ||
    primaryProps?.customRoughness !== undefined ||
    primaryProps?.customMetalness !== undefined ||
    primaryProps?.customOpacity !== undefined,
  );

  const hasSelection = Boolean(primary) && primaryProps !== null && dims !== null && primaryStats !== null;
  const categoryDef = primaryProps
    ? (ARCH_CATEGORIES.find((c) => c.id === primaryProps.category) ?? ARCH_CATEGORIES[0])
    : undefined;
  const objectType = inferObjectType(primary, primaryStats?.triangles ?? 0);

  const patchSelected = (patch: Partial<ArchObjectProps>) => {
    // Validate the entire live batch before either the metadata or PBR write.
    if (!meshIds.length || props.canUpdateArchProps?.(meshIds) === false) return false;
    onUpdateArchProps(meshIds, patch);
    return true;
  };

  /**
   * Material edits write BOTH the architectural props (Rendered mode +
   * schedule) and the live mesh PBR via `onUpdateMeshPbr`, so Three.js
   * restyles the selected mesh in real time.
   */
  const patchMaterial = (
    archPatch: Partial<ArchObjectProps>,
    pbrPatch: { color?: [number, number, number]; opacity?: number; roughness?: number; metalness?: number },
  ) => {
    if (!patchSelected(archPatch)) return;
    if (onUpdateMeshPbr) for (const id of meshIds) onUpdateMeshPbr(id, pbrPatch);
  };

  const parsePushDistance = (): number => {
    const v = Number.parseFloat(pushDistance.replace(",", "."));
    return Number.isFinite(v) ? v : 1;
  };
  const parseInsetRatio = (): number => {
    const trimmed = insetPercent.trim();
    const v = Number.parseFloat(trimmed.replace(",", "."));
    if (!Number.isFinite(v)) return 0.2;
    // Treat values >= 1 or with explicit '%' as percent; keep 0 < v < 1 as fraction shorthand.
    const ratio = trimmed.endsWith("%") || v >= 1 ? v / 100 : v;
    return Math.min(0.95, Math.max(0, ratio));
  };

  const schedule = useMemo(() => {
    interface Bucket { measured:number; count: number; footprint: number; volume: number }
    const byCategory = new Map<string, Bucket>();
    const byLevel = new Map<string, Bucket>();
    let totalFootprint = 0;
    let totalVolume = 0;
    let measured = 0;
    const unavailable = new Set<string>();
    let totalTriangles = 0;
    const addTo = (map: Map<string, Bucket>, key: string, footprint: number, volume: number|null) => {
      const bucket = map.get(key) ?? { measured: 0, count: 0, footprint: 0, volume: 0 };
      bucket.count += 1;
      bucket.footprint += footprint;
      if (volume !== null) { bucket.volume += volume; bucket.measured++; }
      map.set(key, bucket);
    };
    // Without a schedule, only the selected object's volume is displayed.
    for (const mesh of bimMode ? allMeshes : primary ? [primary] : []) {
      const stats = computeMeshStats(mesh);
      const footprint = (stats.max[0] - stats.min[0]) * (stats.max[1] - stats.min[1]);
      const volume = scheduleVolume(stats.volume, props.subdCages?.get(mesh.id), mesh);
      const p = archPropsMap[mesh.id] ?? defaultArchProps(mesh);
      totalFootprint += footprint;
      if (volume === null) unavailable.add(mesh.id);
      else { totalVolume += volume; measured++; }
      totalTriangles += stats.triangles;
      addTo(byCategory, p.category, footprint, volume);
      addTo(byLevel, p.level || "—", footprint, volume);
    }
    return { byCategory, byLevel, totalFootprint, totalVolume, totalTriangles, measured, unavailable };
  }, [allMeshes, archPropsMap, props.subdCages, bimMode, primary]);
  const showVolume = (volume:number, measured:number, count:number) =>
    volumeDisplay(volume * volFactor, measured, count, unitInfo.volSuffix, L("measured only","仅可测"));

  const levelOptions = useMemo(() => {
    const opts = [...localLevels];
    const current = primaryProps?.level;
    if (current && !opts.some((l) => l.id === current)) {
      opts.push({ id: current, name: current, elevation: 0, storyHeight: 0 });
    }
    return opts;
  }, [localLevels, primaryProps?.level]);

  const addLevel = () => {
    setLocalLevels((prev) => {
      const last = prev[prev.length - 1];
      const elevation = last ? last.elevation + (last.storyHeight || 3.9) : 0;
      let n = prev.length + 1;
      let id = `L${n}`;
      while (prev.some((l) => l.id === id)) {
        n += 1;
        id = `L${n}`;
      }
      return [...prev, { id, name: id, elevation, storyHeight: 3.9 }];
    });
  };

  const layerOptions = useMemo(() => {
    const names = layers.map((l) => l.name);
    if (primary && !names.includes(primary.layer)) names.push(primary.layer);
    return names;
  }, [layers, primary]);

  // Only a button eligibility check. Dispatch reacquires both the live
  // edit ticket and its plane; the inspector never owns either one.
  const drawableFace = useMemo(() => {
    if (!props.allowFacePolyline || !subObject) return false;
    const source = allMeshes.find(m => m.id === subObject.meshId);
    return !!source && !!lockFacePlane(source,subObject,()=>true);
  }, [props.allowFacePolyline,subObject,allMeshes]);
  const subKindLabel = subObject
    ? (subObject.kind === "face" ? tr("arch.subFace", "Face") : subObject.kind === "edge" ? tr("arch.subEdge", "Edge") : tr("arch.subVertex", "Vertex"))
    : "";
  const subEdgeLength = subObject?.edgeSegment
    ? Math.hypot(
        subObject.edgeSegment[1][0] - subObject.edgeSegment[0][0],
        subObject.edgeSegment[1][1] - subObject.edgeSegment[0][1],
        subObject.edgeSegment[1][2] - subObject.edgeSegment[0][2],
      )
    : 0;

  const quickActions: { label: string; icon: ReactNode; command: string }[] = [
    { label: tr("cmd.Move", "Move"), icon: <Move size={13} />, command: "Move" },
    { label: tr("cmd.Copy", "Copy"), icon: <Copy size={13} />, command: "Copy" },
    { label: tr("cmd.Rotate", "Rotate"), icon: <RotateCw size={13} />, command: "Rotate" },
    { label: tr("cmd.Mirror", "Mirror"), icon: <FlipHorizontal2 size={13} />, command: "Mirror" },
    { label: tr("cmd.PushPull", "PushPull"), icon: <ArrowUpDown size={13} />, command: "PushPull" },
    { label: tr("cmd.Hide", "Hide"), icon: <Eye size={13} />, command: "Hide" },
    { label: tr("cmd.Lock", "Lock"), icon: <Lock size={13} />, command: "Lock" },
    { label: tr("cmd.Delete", "Delete"), icon: <Trash2 size={13} />, command: "Delete" },
  ];

  // Both docks use the existing live editor and its original mutation gate.
  function renderMaterialsSection() {
    if (!primaryProps) return null;
    return (
          <Section title={L("Materials & PBR", "材质与 PBR")}>
            <div style={{ marginBottom: "10px" }}>
              <span style={S.fieldLabel}>{L("Quick PBR Bar", "快捷 PBR")}</span>
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "6px" }}>
                {ARCH_PBR_PRESETS.map((preset) => {
                  const presetHex = rgbTupleToHex(preset.color);
                  const active =
                    effectiveColor.toLowerCase() === presetHex &&
                    effectiveOpacity === preset.opacity &&
                    effectiveRoughness === preset.roughness &&
                    effectiveMetalness === preset.metalness;
                  return (
                    <button
                      key={preset.name}
                      type="button"
                      title={`${preset.name} · op ${preset.opacity} · rough ${preset.roughness} · metal ${preset.metalness}`}
                      aria-pressed={active}
                      onClick={() =>
                        patchMaterial(
                          {
                            materialId: preset.materialId,
                            customColor: presetHex,
                            customRoughness: preset.roughness,
                            customMetalness: preset.metalness,
                            customOpacity: preset.opacity,
                          },
                          {
                            color: [preset.color[0], preset.color[1], preset.color[2]],
                            opacity: preset.opacity,
                            roughness: preset.roughness,
                            metalness: preset.metalness,
                          },
                        )
                      }
                      style={{
                        cursor: "pointer", display: "flex", alignItems: "center", gap: "4px",
                        textAlign: "left", borderRadius: "7px", padding: "4px 5px", minWidth: 0,
                        boxSizing: "border-box" as const,
                        background: active ? "#24304a" : "#141a22",
                        border: active ? "2px solid #4da3ff" : "1px solid #2b333f",
                        color: "#d7dee8", fontSize: "10px",
                      }}
                    >
                      <span
                        style={{
                          width: "14px", height: "14px", borderRadius: "4px", flexShrink: 0,
                          boxSizing: "border-box" as const,
                          background: presetHex, border: "1px solid rgba(255,255,255,0.25)",
                          opacity: preset.opacity,
                        }}
                      />
                      {/* No nowrap/ellipsis: at ~86px wide the label wraps
                          between words instead of ever truncating. */}
                      <span style={{ minWidth: 0, fontWeight: 600, fontSize: "10px", lineHeight: 1.15, letterSpacing: "-0.02em", whiteSpace: "normal", overflowWrap: "break-word" }}>
                        {preset.name}
                      </span>
                    </button>
                  );
                })}
              </div>
            </div>

            {/* Full architectural material library is BIM-only. */}
            {bimMode && (
              <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "7px", marginBottom: "10px" }}>
                {ARCH_MATERIALS.map((mat) => {
                  const active = primaryProps.materialId === mat.id;
                  return (
                    <button
                      key={mat.id}
                      type="button"
                      title={`${mat.name} · ${mat.nameZh}`}
                      aria-pressed={active}
                      onClick={() =>
                        patchMaterial(
                          {
                            materialId: mat.id,
                            customColor: undefined,
                            customOpacity: undefined,
                            customRoughness: undefined,
                            customMetalness: undefined,
                          },
                          {
                            color: hexToRgbTuple(mat.color),
                            opacity: mat.opacity,
                            roughness: mat.roughness,
                            metalness: mat.metalness,
                          },
                        )
                      }
                      style={{
                        cursor: "pointer", display: "flex", alignItems: "center", gap: "8px",
                        textAlign: "left", borderRadius: "8px", padding: "7px 8px",
                        background: active ? "#24304a" : "#141a22",
                        border: active ? "2px solid #4da3ff" : "1px solid #2b333f",
                        color: "#d7dee8",
                      }}
                    >
                      <span
                        style={{
                          width: "26px", height: "26px", borderRadius: "6px", flexShrink: 0,
                          background: mat.color, border: "1px solid rgba(255,255,255,0.25)",
                          opacity: mat.opacity,
                        }}
                      />
                      <span style={{ minWidth: 0 }}>
                        <span style={{ display: "block", fontSize: "12px", fontWeight: 600, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                          {lang === "zh-CN" ? mat.nameZh : mat.name}
                        </span>
                        <span style={{ display: "block", fontSize: "11px", color: "#7e8b9d", whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                          {lang === "zh-CN" ? mat.name : mat.nameZh}
                        </span>
                      </span>
                    </button>
                  );
                })}
              </div>
            )}

            <label style={S.field}>
              <span style={S.fieldLabel}>{tr("arch.customColor", "Custom Color")}</span>
              <span style={{ display: "flex", gap: "8px", alignItems: "center" }}>
                <input
                  type="color"
                  value={effectiveColor}
                  onChange={(e) =>
                    patchMaterial(
                      { customColor: e.target.value },
                      { color: hexToRgbTuple(e.target.value) },
                    )
                  }
                  style={{ width: "44px", height: "30px", border: "1px solid #39434f", borderRadius: "6px", background: "#0f141b", padding: "2px", cursor: "pointer" }}
                  aria-label="Custom color"
                />
                <code style={{ color: "#9fb0c3", fontSize: "12px" }}>{effectiveColor}</code>
              </span>
            </label>
            <SliderField label={tr("arch.roughness", "Roughness")} value={effectiveRoughness} min={0} max={1} step={0.01}
              onChange={(v) => patchMaterial({ customRoughness: v }, { roughness: v })} />
            <SliderField label={tr("arch.metalness", "Metalness")} value={effectiveMetalness} min={0} max={1} step={0.01}
              onChange={(v) => patchMaterial({ customMetalness: v }, { metalness: v })} />
            <SliderField label={tr("arch.opacity", "Opacity")} value={effectiveOpacity} min={0} max={1} step={0.01}
              onChange={(v) => patchMaterial({ customOpacity: v }, { opacity: v })} />
            {hasCustomMaterialOverrides && (
              <button
                type="button"
                style={{ ...S.btn, width: "100%" }}
                onClick={() =>
                  patchMaterial(
                    {
                      customColor: undefined,
                      customRoughness: undefined,
                      customMetalness: undefined,
                      customOpacity: undefined,
                    },
                    {
                      color: hexToRgbTuple(material.color),
                      opacity: material.opacity,
                      roughness: material.roughness,
                      metalness: material.metalness,
                    },
                  )
                }
              >
                {tr("arch.resetMaterial", "Reset material overrides")}
              </button>
            )}
          </Section>
    );
  }

  if (props.section === "materials") {
    return <div style={S.root} aria-label={L("Materials", "材质")}>
      {hasSelection && props.canUpdateArchProps?.(meshIds) !== false ? renderMaterialsSection() :
        <p style={S.hint}>{L("Select an object with editable materials.", "选取可编辑材质的物件。")}</p>}
    </div>;
  }

  const bimToggleLabel = L("BIM / Arch Mode (Optional)", "BIM / 建筑模式 (可选)");

  return (
    <div style={S.root}>
      {/* --------------------------- BIM mode switch --------------------------- */}
      <div style={S.bimBar}>
        <Building2 size={15} style={{ color: bimMode ? "#ffb020" : "#8fa0b5", flexShrink: 0 }} />
        <span style={{ flex: 1, fontWeight: 600, fontSize: "12px", color: bimMode ? "#ffd166" : "#c9d3e0" }}>
          {bimToggleLabel}
        </span>
        <button
          type="button"
          role="switch"
          aria-checked={bimMode}
          aria-label={bimToggleLabel}
          title={bimToggleLabel}
          onClick={() => toggleBimMode(!bimMode)}
          style={{ ...S.switchTrack, background: bimMode ? "#2563eb" : "#2a323e", borderColor: bimMode ? "#2f6fed" : "#3a4452" }}
        >
          <span style={{ ...S.switchThumb, left: bimMode ? "18px" : "2px" }} />
        </button>
      </div>

      {props.bimTree?.(bimMode)}
      {hasSelection && primary && primaryProps && dims && primaryStats && (
        <button type="button" style={S.btn} onKeyDown={quickActionKeys}
          aria-label={L("Jump to Quick Actions", "跳转到快捷操作")}
          onClick={() => {
            const section = quickSection.current;
            const header = section?.querySelector<HTMLButtonElement>("button[aria-expanded]");
            if (!header) return;
            if (header.getAttribute("aria-expanded") === "false") header.click();
            header.focus({ preventScroll: true });
            requestAnimationFrame(() => {
              if (!header.isConnected || document.activeElement !== header) return;
              section?.scrollIntoView({ block: "nearest", inline: "nearest" });
            });
          }}>
          <ChevronDown size={13} /> {tr("arch.quickActions", "Quick Actions")}
        </button>
      )}

      {/* ------------------------- Sub-object card ------------------------- */}
      {exact && exactKind && (
        <section style={{ ...S.section, borderColor: "var(--gold)" }} aria-label={tr("arch.exactSelection")} data-testid="exact-v2-selection-card">
          <div style={S.sectionBody}>
            <div style={{ display: "flex", alignItems: "center", gap: 6, color: "var(--gold)" }}>
              <Crosshair size={15} aria-hidden="true" />
              <strong>{tr("arch.exactV2")} · {tr(exactKind === "body" ? "arch.exactBody" : exactKind === "face" ? "arch.subFace" : "arch.subEdge")}</strong>
            </div>
            <div style={S.statRow}><span>{tr("arch.exactBodyId")}</span><code>{exact.pick.bodyId}</code></div>
            {exactKind !== "body" && (
              <div style={S.statRow}><span>{tr(exactKind === "face" ? "arch.exactFaceId" : "arch.exactEdgeId")}</span><code>{exact.pick.id}</code></div>
            )}
            {exactKind === "body" ? <ExactInspectorMassV2 pick={exact.pick} read={props.inspectExactMass} units={units} language={lang}/>
              : <p style={{ ...S.hint, color: "var(--text-2)" }}>{tr("arch.exactMassHint")}</p>}
          </div>
        </section>
      )}
      {!exactKind && exactMultiCount > 0 && exactV2MultiSelection && (
        <section style={{ ...S.section, borderColor: "var(--gold)" }} aria-label={tr("arch.exactSelection")} data-testid="exact-v2-multi-selection-card">
          <div style={S.sectionBody}>
            <div style={{ display: "flex", alignItems: "center", gap: 6, color: "var(--gold)" }}>
              <Crosshair size={15} aria-hidden="true" />
              <strong>{tr("arch.exactV2")} · {L(`${exactMultiCount} objects selected`, `已选 ${exactMultiCount} 个精确对象`)}</strong>
            </div>
            {exactV2MultiSelection.bodyIds.length > 0 && (
              <div style={S.statRow}><span>{L("Bodies", "实体")}</span><span>{exactV2MultiSelection.bodyIds.length}</span></div>
            )}
            {exactV2MultiSelection.curveIds.length > 0 && (
              <div style={S.statRow}><span>{L("Curves", "曲线")}</span><span>{exactV2MultiSelection.curveIds.length}</span></div>
            )}
            {exactV2MultiSelection.pointIds.length > 0 && (
              <div style={S.statRow}><span>{L("Points", "点")}</span><span>{exactV2MultiSelection.pointIds.length}</span></div>
            )}
            <div style={{ display: "flex", flexWrap: "wrap", gap: 4, marginTop: 4 }}>
              {exactMultiIds.slice(0, 8).map(id => <code key={id} style={{ fontSize: "11px" }}>{id}</code>)}
              {exactMultiIds.length > 8 && (
                <span style={{ ...S.hint, margin: 0 }}>+{exactMultiIds.length - 8}</span>
              )}
            </div>
          </div>
        </section>
      )}
      {props.nativeQuantityPanel}
      {!exactKind && exactMultiCount === 0 && subObject && (
        <section style={S.subCard} aria-label={tr("arch.subObject", "Sub-object selection")}>
          <div style={{ display: "flex", alignItems: "center", gap: "6px", marginBottom: "8px" }}>
            <Crosshair size={15} style={{ color: "#ffb020" }} />
            <strong style={{ color: "#ffd166", fontSize: "13px" }}>{tr("arch.subObject", "Sub-Object")}: {subKindLabel}</strong>
            <span style={{ color: "#8fa0b5", fontSize: "11px" }}>{tr("arch.subCtrlHint", "Ctrl+Shift select")}</span>
            <span style={{ flex: 1 }} />
            <button type="button" style={{ ...S.btn, padding: "3px 6px" }} onClick={onClearSubObject} aria-label={tr("arch.clearSubAria", "Clear sub-object selection")}>
              <X size={13} />
            </button>
          </div>

          {subObject.kind === "edge" ? (
            <div style={S.statRow}>
              <span style={{ color: "#8fa0b5" }}>{tr("arch.edgeLength", "Edge Length")}</span>
              <span>{fmt(subEdgeLength * factor)} {unitInfo.suffix}</span>
            </div>
          ) : (
            <div style={S.statRow}>
              <span style={{ color: "#8fa0b5" }}>{tr("arch.faceArea", "Selected Face Area")}</span>
              <span>{fmt(subObject.area * areaFactor)} {unitInfo.areaSuffix}</span>
            </div>
          )}
          <div style={S.statRow}>
            <span style={{ color: "#8fa0b5" }}>{tr("arch.normal", "Normal")}</span>
            <code style={{ color: "#ffd166" }}>
              ({fmt(subObject.normal[0])}, {fmt(subObject.normal[1])}, {fmt(subObject.normal[2])})
            </code>
          </div>
          <div style={S.statRow}>
            <span style={{ color: "#8fa0b5" }}>{tr("arch.centroid", "Centroid")}</span>
            <code style={{ color: "#c9d3e0" }}>
              ({fmt(subObject.centroid[0] * factor)}, {fmt(subObject.centroid[1] * factor)}, {fmt(subObject.centroid[2] * factor)})
            </code>
          </div>
          <div style={S.statRow}>
            <span style={{ color: "#8fa0b5" }}>{tr("arch.triangles", "Triangles")}</span>
            <span>{subObject.triangleIndices.length}</span>
          </div>

          {drawableFace && (
            <button type="button" style={{ ...S.btn, marginTop: "8px" }}
              title="Polyline OnFace" onClick={() => onRunCommand("Polyline OnFace")}>
              {L("Draw polyline on face","在面上画折线")}
            </button>
          )}

          <label style={{ ...S.field, marginTop: "10px" }}>
            <span style={S.fieldLabel}>{tr("arch.pushPullDistance", "PushPull distance")} ({unitInfo.suffix})</span>
            <input
              type="text"
              inputMode="decimal"
              value={pushDistance}
              onChange={(e) => setPushDistance(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") { onSubObjectPushPull(parsePushDistance() * (factor !== 0 ? 1 / factor : 1), true); e.currentTarget.blur(); }
                if (e.key === "Escape") { e.preventDefault(); e.currentTarget.blur(); }
              }}
              style={{ ...S.input, borderColor: "#8a6a1f" }}
              aria-label={tr("arch.pushPullDistance", "PushPull distance")}
            />
          </label>

          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "6px" }}>
            <button type="button" style={S.btnGold} onClick={() => onSubObjectPushPull(parsePushDistance() * (factor !== 0 ? 1 / factor : 1), true)}>
              {tr("arch.pushPullExtrude", "Push/Pull (Extrude)")}
            </button>
            <button type="button" style={S.btn} onClick={() => onSubObjectPushPull(parsePushDistance() * (factor !== 0 ? 1 / factor : 1), false)}>
              {tr("arch.pushPullExtend", "Move Face (Extend)")}
            </button>
          </div>

          <label style={{ ...S.field, marginTop: "8px" }}>
            <span style={S.fieldLabel}>{tr("arch.insetPercent", "Inset (%)")}</span>
            <input
              type="text"
              inputMode="decimal"
              value={insetPercent}
              onChange={(e) => setInsetPercent(e.target.value)}
              onKeyDown={(e) => {
                if (e.key === "Enter") { onSubObjectInset(parseInsetRatio()); e.currentTarget.blur(); }
                if (e.key === "Escape") { e.preventDefault(); e.currentTarget.blur(); }
              }}
              style={S.input}
              aria-label={tr("arch.insetPercent", "Inset percent")}
            />
          </label>
          <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "6px" }}>
            <button type="button" style={S.btn} onClick={() => onSubObjectInset(parseInsetRatio())}>
              {tr("arch.insetFace", "Inset Face")}
            </button>
            <button
              type="button"
              style={{ ...S.btn, borderColor: "#7a3b3b", color: "#ffb3b3" }}
              onClick={onSubObjectDelete}
            >
              {tr("arch.deleteFace", "Delete Face")}
            </button>
          </div>
          <button
            type="button"
            style={{ ...S.btn, width: "100%", marginTop: "6px" }}
            onClick={onClearSubObject}
          >
            {tr("arch.clearSub", "Clear Sub-Select (Esc)")}
          </button>
        </section>
      )}

      {/* ----------------- Group / Block context banners ----------------- */}
      {groupEditCtx && (
        <section
          data-testid="inspector-edit-banner"
          style={{
            display: "flex", alignItems: "center", gap: "8px",
            flexWrap: groupEditCtx.kind === "block" ? "wrap" : "nowrap",
            background: groupEditCtx.kind === "block" ? "#12222f" : "#2a2210",
            border: `1px solid ${groupEditCtx.kind === "block" ? "#3b82f6" : "#ffb020"}`,
            borderRadius: "8px", padding: "8px 10px",
          }}
        >
          <Layers size={14} style={{ color: groupEditCtx.kind === "block" ? "#7dd3fc" : "#ffd166", flexShrink: 0 }} />
          <span style={{ flex: 1, fontWeight: 700, fontSize: "12px", color: groupEditCtx.kind === "block" ? "#bae6fd" : "#ffd166" }}>
            {groupEditCtx.kind === "group"
              ? `${L("Editing Group", "正在编辑编组")}: ${groupEditCtx.name}`
              : `${L("Editing Block", "正在编辑图块")}: ${groupEditCtx.blockName}`}
          </span>
          <button type="button" style={S.btn} onClick={() => onExitGroupEdit?.()}>
            {L("Exit Edit (Esc)", "退出编辑 (Esc)")}
          </button>
          {groupEditCtx.kind === "block" && (
            <span style={{ flexBasis: "100%", fontSize: "11px", lineHeight: 1.45, color: "#bae6fd" }}>
              {L("Regular material edits affect selected members only. Adding a Box or Line changes all instances of this block.",
                "普通材质编辑只影响选中成员。用 Box 或 Line 新增的对象会出现在这个图块的所有实例中。")}
              {props.onDefinitionAppearance && selectedMeshes.length===1 && primary && primaryProps && !subObject && (
                <DefinitionPreset key={primary.id+":"+primaryProps.materialId} zh={lang==="zh-CN"}
                  apply={presetId=>props.onDefinitionAppearance?.(primary.id,primaryProps.materialId,presetId)} />
              )}
            </span>
          )}
        </section>
      )}

      {!groupEditCtx && selectedGroup && (
        <section data-testid="inspector-group-header" style={{ ...S.section, borderColor: "#3f6ea8" }}>
          <div style={{ ...S.sectionBody, paddingBottom: "8px" }}>
            <div style={{ display: "flex", alignItems: "center", gap: "8px", marginBottom: "8px" }}>
              <span style={{
                background: "#1d3a5c", border: "1px solid #3f6ea8", borderRadius: "999px",
                padding: "1px 8px", fontSize: "11px", fontWeight: 700, color: "#9cc9ff",
              }}>
                {L("Group", "编组 · Group")}
              </span>
              <strong style={{ flex: 1, color: "#e6edf5", fontSize: "13px", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {selectedGroup.name}
              </strong>
              <span style={{ color: "#8fa0b5", fontSize: "11px", flexShrink: 0 }}>
                {selectedGroup.memberCount} {L("objects", "个对象")}
              </span>
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "6px" }}>
              <button type="button" style={S.btnGold} onClick={() => onEnterGroupEdit?.()}>
                {L("Enter Group", "进入编组")}
              </button>
              <button type="button" style={S.btn} onClick={() => onRunCommand("Ungroup")}>
                {L("Ungroup", "取消编组")}
              </button>
            </div>
          </div>
        </section>
      )}

      {!groupEditCtx && selectedBlock && (
        <section data-testid="inspector-block-header" style={{ ...S.section, borderColor: "#8a6a1f" }}>
          <div style={{ ...S.sectionBody, paddingBottom: "8px" }}>
            <div style={{ display: "flex", alignItems: "center", gap: "8px", marginBottom: "8px" }}>
              <span style={{
                background: "#38290c", border: "1px solid #8a6a1f", borderRadius: "999px",
                padding: "1px 8px", fontSize: "11px", fontWeight: 700, color: "#ffd166",
              }}>
                {L("Block", "图块 · Block")}
              </span>
              <strong style={{ flex: 1, color: "#e6edf5", fontSize: "13px", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {selectedBlock.name}
              </strong>
              <span style={{ color: "#8fa0b5", fontSize: "11px", flexShrink: 0 }}>
                {selectedBlock.instanceCount} {L("linked instance(s)", "个关联实例")}
              </span>
            </div>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "6px" }}>
              <button type="button" style={S.btnGold} onClick={() => onEnterGroupEdit?.()}>
                {L("Edit Block", "编辑图块")}
              </button>
              <button type="button" style={S.btn} onClick={() => onRunCommand("ExplodeBlock")}>
                {L("Explode", "炸开")}
              </button>
            </div>
          </div>
        </section>
      )}

      {!hasSelection && !subObject && !exactKind && exactMultiCount === 0 && (
        <section style={S.section}>
          <div style={{ ...S.sectionBody, textAlign: "center", padding: "18px 14px" }}>
            <Box size={22} style={{ color: "#5f7089" }} />
            <div style={{ marginTop: "6px", color: "#c9d3e0", fontWeight: 600 }}>{tr("arch.noSelection", "No object selected")}</div>
            <p style={S.hint}>
              {tr("arch.noSelectionHint", "Click geometry in the viewport to edit its properties. Ctrl+Shift+Click a face for sub-object PushPull.")}
            </p>
          </div>
        </section>
      )}

      {hasSelection && primary && primaryProps && dims && primaryStats && (
        <>
          {/* ----------------------- Object Properties ----------------------- */}
          <Section title={L("Object Properties", "对象属性")} badge={meshIds.length > 1 ? `${meshIds.length} ${tr("arch.selectedSuffix", "selected")}` : undefined}>
            <label style={S.field}>
              <span style={S.fieldLabel}>{tr("arch.name", "Name")}</span>
              <input
                key={`${primary.id}:${primary.name}`}
                type="text"
                defaultValue={primary.name}
                onBlur={(e) => {
                  const trimmed = e.target.value.trim();
                  if (!trimmed || trimmed === primary.name) {
                    e.currentTarget.value = primary.name;
                    return;
                  }
                  onRenameMesh(primary.id, trimmed);
                }}
                onKeyDown={(e) => {
                  if (e.key === "Enter") { e.preventDefault(); e.currentTarget.blur(); }
                  if (e.key === "Escape") { e.preventDefault(); e.currentTarget.value = primary.name; e.currentTarget.blur(); }
                }}
                style={S.input}
                aria-label={tr("arch.name", "Object name")}
                spellCheck={false}
              />
            </label>

            <label style={S.field}>
              <span style={S.fieldLabel}>{tr("arch.layer", "Layer")}</span>
              <select
                value={primary.layer}
                onChange={(e) => onAssignLayer(meshIds, e.target.value)}
                style={S.select}
                aria-label="Layer"
              >
                {layerOptions.map((name) => (
                  <option key={name} value={name}>{name}</option>
                ))}
              </select>
            </label>

            <div style={{ ...S.statRow, borderBottom: "none", marginBottom: 0 }}>
              <span style={{ color: "#8fa0b5" }}>{L("Object Type", "对象类型")}</span>
              <strong style={{ color: "#e6edf5" }}>{objectType}</strong>
            </div>
          </Section>

          {/* --------------------- Dimensions & Bounds -------------------- */}
          <Section title={L("Dimensions & Bounds", "尺寸与边界")}>
            <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "8px" }}>
              <DimensionField
                label={tr("arch.baseElevation", "Base Elevation")}
                valueModel={dims.baseElevation}
                factor={factor}
                suffix={unitInfo.suffix}
                onCommitModel={(v) => onResizeMesh(primary.id, { baseElevation: v })}
              />
              <DimensionField
                label={tr("arch.height", "Height")}
                valueModel={dims.height}
                factor={factor}
                suffix={unitInfo.suffix}
                onCommitModel={(v) => onResizeMesh(primary.id, { height: v })}
              />
              <DimensionField
                label={tr("arch.width", "Width")}
                valueModel={dims.width}
                factor={factor}
                suffix={unitInfo.suffix}
                onCommitModel={(v) => onResizeMesh(primary.id, { width: v })}
              />
              <DimensionField
                label={tr("arch.depth", "Depth")}
                valueModel={dims.depth}
                factor={factor}
                suffix={unitInfo.suffix}
                onCommitModel={(v) => onResizeMesh(primary.id, { depth: v })}
              />
            </div>
            <p style={{ ...S.hint, margin: "0 0 6px" }}>{tr("arch.dimensionsHint", "Typing a dimension and pressing Enter / blur resizes the element live.")}</p>

            <div style={S.statRow}>
              <span style={{ color: "#8fa0b5" }}>{L("Area", "面积")}</span>
              <span>{fmt(dims.footprint * areaFactor)} {unitInfo.areaSuffix}</span>
            </div>
            <div style={{ ...S.statRow, borderBottom: "none" }}>
              <span style={{ color: "#8fa0b5" }}>{tr("arch.volume", "Volume")}</span>
              <span>{showVolume(Math.abs(primaryStats.volume), schedule.unavailable.has(primary.id) ? 0 : 1, 1)}</span>
            </div>
          </Section>

          {renderMaterialsSection()}

          {/* --------------------------- Quick Actions --------------------------- */}
          <div ref={quickSection} onKeyDown={quickActionKeys}>
          <Section title={tr("arch.quickActions", "Quick Actions")}>
            <div
              style={{
                display: "grid",
                gridTemplateColumns: "repeat(auto-fit, minmax(min(100%, 84px), 1fr))",
                gap: "6px",
              }}
            >
              {quickActions.map((action) => (
                <button
                  key={action.label}
                  type="button"
                  style={{
                    ...S.btn,
                    minWidth: 0,
                    padding: "5px 4px",
                    whiteSpace: "normal",
                    overflowWrap: "break-word",
                    textAlign: "center",
                    lineHeight: 1.25,
                  }}
                  onClick={() => onRunCommand(action.command)}
                  aria-label={action.label}
                >
                  {action.icon} {action.label}
                </button>
              ))}
            </div>
          </Section>
          </div>

          {/* --------------------------- BIM sections --------------------------- */}
          {bimMode && (
            <>
              <Section title={L("BIM Identity", "BIM 信息")}>
                <label style={S.field}>
                  <span style={S.fieldLabel}>{tr("arch.category", "BIM Category")}</span>
                  <span style={{ display: "flex", alignItems: "center", gap: "8px" }}>
                    <span
                      title={categoryDef ? `${categoryDef.label} · ${categoryDef.labelZh}` : undefined}
                      style={{
                        width: "14px", height: "14px", borderRadius: "4px", flexShrink: 0,
                        background: categoryDef?.defaultColor ?? "#b9bec7", border: "1px solid #39434f",
                      }}
                    />
                    <select
                      value={primaryProps.category}
                      onChange={(e) => patchSelected({ category: e.target.value as ArchCategory })}
                      style={S.select}
                      aria-label={tr("arch.category", "BIM category")}
                    >
                      {ARCH_CATEGORIES.map((c) => (
                        <option key={c.id} value={c.id}>{tr(`arch.category.${c.id}`, c.label)}</option>
                      ))}
                    </select>
                  </span>
                </label>

                <div style={{ display: "grid", gridTemplateColumns: "1fr 1fr", gap: "8px" }}>
                  <label style={S.field}>
                    <span style={S.fieldLabel}>{tr("arch.level", "Level")}</span>
                    <select
                      value={primaryProps.level}
                      onChange={(e) => patchSelected({ level: e.target.value })}
                      style={S.select}
                      aria-label="Building level"
                    >
                      <option value="">{L("Unassigned", "未指定")}</option>
                      {levelOptions.map((level) => (
                        <option key={level.id} value={level.id}>
                          {level.name} {fmt(level.elevation, 1)}m
                        </option>
                      ))}
                    </select>
                  </label>
                  <label style={S.field}>
                    <span style={S.fieldLabel}>{tr("arch.mark", "Mark")}</span>
                    <input
                      key={`${primary.id}:mark:${primaryProps.mark}`}
                      type="text"
                      defaultValue={primaryProps.mark}
                      onBlur={(e) => { if (e.target.value !== primaryProps.mark) patchSelected({ mark: e.target.value }); }}
                      onKeyDown={(e) => {
                        if (e.key === "Enter") { e.preventDefault(); e.currentTarget.blur(); }
                        if (e.key === "Escape") { e.preventDefault(); e.currentTarget.value = primaryProps.mark; e.currentTarget.blur(); }
                      }}
                      style={S.input}
                      placeholder="e.g. W-101"
                      aria-label="Mark"
                      spellCheck={false}
                    />
                  </label>
                </div>

                <label style={{ ...S.field, marginBottom: 0 }}>
                  <span style={S.fieldLabel}>{tr("arch.comments", "Comments")}</span>
                  <textarea
                    key={`${primary.id}:comments:${primaryProps.comments}`}
                    defaultValue={primaryProps.comments}
                    onBlur={(e) => { if (e.target.value !== primaryProps.comments) patchSelected({ comments: e.target.value }); }}
                    onKeyDown={(e) => {
                      if (e.key === "Escape") { e.preventDefault(); e.currentTarget.value = primaryProps.comments; e.currentTarget.blur(); }
                    }}
                    rows={2}
                    style={{ ...S.input, resize: "vertical" }}
                    aria-label="Comments"
                  />
                </label>
                {meshIds.length > 1 && (
                  <p style={{ ...S.hint, marginTop: "6px" }}>
                    {L(
                      `Category, level, mark, layer and material edits apply to all ${meshIds.length} selected objects.`,
                      `类别、楼层、标记、图层和材质修改将应用到全部 ${meshIds.length} 个选中对象。`,
                    )}
                  </p>
                )}
              </Section>

              <Section title={L("Levels", "楼层")} badge={`${localLevels.length}`} icon={<Building2 size={14} />}>
                {localLevels.length === 0 ? (
                  <p style={S.hint}>
                    {L("No levels yet. Add floors only when you need them.", "尚未添加楼层。需要时再添加。")}
                  </p>
                ) : (
                  <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "12px" }}>
                    <thead>
                      <tr style={{ color: "#8fa0b5", textAlign: "left" }}>
                        <th style={{ padding: "4px 6px", borderBottom: "1px solid #2b333f" }}>{L("Level", "楼层")}</th>
                        <th style={{ padding: "4px 6px", borderBottom: "1px solid #2b333f" }}>{L("Elevation", "标高")}</th>
                        <th style={{ padding: "4px 6px", borderBottom: "1px solid #2b333f" }}>{L("Story height", "层高")}</th>
                      </tr>
                    </thead>
                    <tbody>
                      {localLevels.map((level) => (
                        <tr key={level.id}>
                          <td style={{ padding: "5px 6px", borderBottom: "1px solid #232b36" }}>{level.name}</td>
                          <td style={{ padding: "5px 6px", borderBottom: "1px solid #232b36" }}>{fmt(level.elevation, 1)} m</td>
                          <td style={{ padding: "5px 6px", borderBottom: "1px solid #232b36" }}>{fmt(level.storyHeight, 1)} m</td>
                        </tr>
                      ))}
                    </tbody>
                  </table>
                )}
                <button type="button" style={{ ...S.btn, width: "100%", marginTop: "8px" }} onClick={addLevel}>
                  <Plus size={13} /> {L("Add Level", "添加楼层")}
                </button>
              </Section>
            </>
          )}
        </>
      )}

      {/* ------------------------- Building Schedule ------------------------- */}
      {bimMode && (
        <Section
          title={tr("arch.schedule", "Building Schedule")}
          icon={<ClipboardList size={14} />}
          defaultOpen={false}
          badge={`${allMeshes.length} ${tr("arch.objectsSuffix", "objects")}`}
        >
          <button
            type="button"
            style={{ ...S.btn, width: "100%", marginBottom: "10px" }}
            onClick={() => onRunCommand("ExportTakeoffCSV")}
          >
            {tr("arch.exportTakeoffCsv", "Export Takeoff CSV")}
          </button>
          {allMeshes.length === 0 ? (
            <p style={S.hint}>{tr("arch.scheduleEmpty", "No architectural objects in the document yet.")}</p>
          ) : (
            <>
              <div style={S.statRow}>
                <span style={{ color: "#8fa0b5" }}>{tr("arch.totalGfa", "Total GFA / Footprint Area")}</span>
                <strong>{fmt(schedule.totalFootprint * areaFactor)} {unitInfo.areaSuffix}</strong>
              </div>
              <div style={S.statRow}>
                <span style={{ color: "#8fa0b5" }}>{tr("arch.totalVolume", "Total Volume")}</span>
                <strong>{showVolume(schedule.totalVolume, schedule.measured, allMeshes.length)}</strong>
              </div>
              <div style={{ ...S.statRow, borderBottom: "none" }}>
                <span style={{ color: "#8fa0b5" }}>{tr("arch.totalTriangles", "Total Triangles")}</span>
                <span>{schedule.totalTriangles.toLocaleString()}</span>
              </div>

              <div style={{ color: "#8fa0b5", fontWeight: 700, fontSize: "11px", textTransform: "uppercase", letterSpacing: "0.05em", margin: "12px 0 4px" }}>
                {tr("arch.byCategory", "By Category")}
              </div>
              <table style={S.table}>
                <colgroup>
                  <col style={{ width: "32%" }} />
                  <col style={{ width: "15%" }} />
                  <col style={{ width: "26%" }} />
                  <col style={{ width: "27%" }} />
                </colgroup>
                <thead>
                  <tr>
                    <th style={S.th}>{tr("arch.colCategory", "Category")}</th>
                    <th style={S.th}>{tr("arch.colCount", "Count")}</th>
                    <th style={S.th}>{tr("arch.colFootprint", "Footprint")}</th>
                    <th style={S.th}>{tr("arch.colVolume", "Volume")}</th>
                  </tr>
                </thead>
                <tbody>
                  {[...schedule.byCategory.entries()].map(([key, bucket]) => (
                    <tr key={key}>
                      <td style={S.td}>{tr(`arch.category.${key}`, key)}</td>
                      <td style={S.td}>{bucket.count}</td>
                      <td style={S.td}>{fmt(bucket.footprint * areaFactor)} {unitInfo.areaSuffix}</td>
                      <td style={S.td}>{showVolume(bucket.volume, bucket.measured, bucket.count)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>

              <div style={{ color: "#8fa0b5", fontWeight: 700, fontSize: "11px", textTransform: "uppercase", letterSpacing: "0.05em", margin: "12px 0 4px" }}>
                {tr("arch.byLevel", "By Level")}
              </div>
              <table style={S.table}>
                <colgroup>
                  <col style={{ width: "32%" }} />
                  <col style={{ width: "15%" }} />
                  <col style={{ width: "26%" }} />
                  <col style={{ width: "27%" }} />
                </colgroup>
                <thead>
                  <tr>
                    <th style={S.th}>{tr("arch.colLevel", "Level")}</th>
                    <th style={S.th}>{tr("arch.colCount", "Count")}</th>
                    <th style={S.th}>{tr("arch.colFootprint", "Footprint")}</th>
                    <th style={S.th}>{tr("arch.colVolume", "Volume")}</th>
                  </tr>
                </thead>
                <tbody>
                  {[...schedule.byLevel.entries()].map(([key, bucket]) => (
                    <tr key={key}>
                      <td style={S.td}>{key}</td>
                      <td style={S.td}>{bucket.count}</td>
                      <td style={S.td}>{fmt(bucket.footprint * areaFactor)} {unitInfo.areaSuffix}</td>
                      <td style={S.td}>{showVolume(bucket.volume, bucket.measured, bucket.count)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            </>
          )}
        </Section>
      )}
    </div>
  );
}
