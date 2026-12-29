import { desktopReview, hasDesktopPlan } from "../ai/desktopPlan";
import {planLocalAiExactBoxV2} from "../ai/exactBoxPlanV2";
import type {AiExactActionV2,AiExactBoxMetresV2} from "../ai/exactAiActionV2";
import { bindSelectedExtrude,readSelectedExtrudeIntent,stillCurrent,type ExtrudeSelection } from "../ai/selectedExactExtrudeIntent";
import type { CanonicalExtrusionInput } from "../ai/selectedExactExtrudeIntent";
import { localUsage, tokenUsageNote } from "../ai/tomoTokenUsage";
import type { DrawingPreparation } from "../app/aiDrawingEvidence";
import { drawingInputNotice,usesLocalDrawingCandidate } from "../ai/drawingIntent";
import { reviewLines, reviewSources } from "../ai/reviewReading";
import { measurementHint, selectionElevation } from "../ai/selectedElevation";
import type { CurveData, TriMeshData } from "../types/blueprint";
import { measureOutline, courtyardReading } from "../ai/selectedOutline";
import { asksToMove, moveHelp, moveHelpFor } from "../ai/selectedMove";
import { useEffect, useMemo, useRef, useState } from "react";
import type { ChangeEvent, CSSProperties } from "react";
import {
  ChevronDown,
  ChevronUp,
  KeyRound,
  Loader2,
  Play,
  Plus,
  Settings2,
  Sparkles,
  Trash2,
  Undo2,
  Wand2,
  X,
} from "lucide-react";
import type { AppLanguage } from "../i18n/index";
import {
  BUILTIN_TOMO_SKILLS,
  TOMO_AI_PROVIDERS,
  generateTomoAiPlan,
  changeTomoAiConfig,
  loadCustomTomoSkills,
  loadTomoAiConfig,
  parseSkillMarkdown,
  planTomoAiLocal,
  saveCustomTomoSkills,
  saveTomoAiConfig,
} from "../ai/tomoAiEngine";
import type { TomoAiProviderConfig, TomoAiProviderId, TomoSkill } from "../ai/tomoAiEngine";
import { createPlanRequestGate } from "../ai/planRequest";
import { isAutomaticSheetWish, loadSheetPreview } from "../ai/drawingSheetReadout";
import type { DrawingSheetReader, SheetPreviewLease } from "../ai/drawingSheetReadout";
import { TomoAIDrawingSheetPreview } from "./TomoAIDrawingSheetPreview";

/* ------------------------------------------------------------------ */
/* Wave R9-1B: TOMO3D `TomoAI` natural-language CAD assistant.       */
/* Deterministic, on-device rule-based generator — no external APIs,  */
/* no API keys. The generated TOMO3D command script is editable in */
/* the panel and executed line-by-line on the live scene via the      */
/* normal command pipeline (`onRunCommand`).                          */
/* ------------------------------------------------------------------ */

export interface TomoAIPromptSignal {
  seq: number;
  prompt: string;
  session: object;
}

type MoveReceipt = { kind:"block"|"mesh"; name:string; preview:string; cancel:()=>void; confirm:()=>boolean };

type AiExtrusionReceipt={confirm():boolean;cancel():void};

export interface TomoAIPanelProps {
  eligibleBlock?: string | null;
  prepareExactBoxV2?: (metres:AiExactBoxMetresV2)=>AiExactActionV2|undefined;
  exactProjectLocked?: ()=>boolean;
  readExactExtrudeSelection?: ()=>ExtrudeSelection;
  prepareExactExtrusion?: (input:CanonicalExtrusionInput)=>Promise<AiExtrusionReceipt>;
  exactOnlyPilot?: boolean;
  prepareMove?: (prompt:string)=>MoveReceipt|null;
  prepareDrawing?: (height:string)=>DrawingPreparation;
  /** Optional local, live-source advisory evidence. No model authority can pass this port. */
  drawingSheetReader?: DrawingSheetReader;
  open: boolean;
  onClose: () => void;
  onRunCommand: (cmd: string) => boolean | void;
  isCurrentProject?: () => boolean;
  language?: AppLanguage;
  /** `TomoAI Prompt="…"` from the command line lands here (seq-gated). */
  promptSignal?: TomoAIPromptSignal | null;
  /** Current Rhino selection size, used by local Plan shortcuts. */
  selectedCount?: number;
  measurementCounts?: { meshes: number; curves: number };
  elevationMeshes?: readonly TriMeshData[];
  courtyardPair?: readonly CurveData[];
  selectedOutline?: CurveData;
}

const WORD_NUMBERS: Record<string, number> = {
  one: 1, two: 2, three: 3, four: 4, five: 5,
  six: 6, seven: 7, eight: 8, nine: 9, ten: 10,
  eleven: 11, twelve: 12, twenty: 20, thirty: 30,
};

function fmt(n: number): string {
  return String(parseFloat(n.toFixed(2)));
}

/** First explicit size in the prompt (`12m`, `20 m wide`, `40ft`); feet convert to metres. */
function parseSize(text: string, fallback: number): number {
  const m = text.match(/(\d+(?:\.\d+)?)\s*(m\b|metres?\b|meters?\b|ft\b|feet\b|')/i);
  if (!m) return fallback;
  const value = parseFloat(m[1] as string);
  if (!Number.isFinite(value) || value <= 0) return fallback;
  const unit = (m[2] as string).toLowerCase();
  const metric = unit.startsWith("ft") || unit === "'" ? value * 0.3048 : value;
  return Math.max(0.5, metric);
}

/** Story/floor count from digits (`3-story`) or words (`three stories`). */
function parseStories(text: string): number | null {
  const digit = text.match(/(\d+)\s*(?:-| )?(?:story|stories|storey|storeys|floor|floors|level|levels)\b/i);
  if (digit) {
    const n = parseInt(digit[1] as string, 10);
    if (Number.isFinite(n) && n > 0) return Math.min(n, 60);
  }
  const word = text.match(
    /\b(one|two|three|four|five|six|seven|eight|nine|ten)\b\s*(?:-| )?(?:story|stories|storey|storeys|floor|floors|level|levels)\b/i,
  );
  if (word) return WORD_NUMBERS[(word[1] as string).toLowerCase()] ?? null;
  return null;
}

function box(w: number, d: number, h: number, cx: number, cy: number, cz: number): string {
  return `Box Width=${fmt(w)} Depth=${fmt(d)} Height=${fmt(h)} Center=${fmt(cx)},${fmt(cy)},${fmt(cz)}`;
}

function cylinder(r: number, h: number, cx: number, cy: number, cz: number): string {
  return `Cylinder Radius=${fmt(r)} Height=${fmt(h)} Center=${fmt(cx)},${fmt(cy)},${fmt(cz)}`;
}

/**
 * Deterministic rule-based CAD generator: natural-language prompt in,
 * an editable TOMO3D command script (one command per line) out.
 * Pure function — same prompt always yields the same script.
 */
function generateLegacyTomoAIScript(prompt: string): string[] {
  const text = (prompt ?? "").trim().toLowerCase();
  if (!text) {
    return [
      "# TomoAI: describe a building, pavilion or bridge above, then press Generate. #",
      box(12, 8, 6, 0, 0, 3),
    ];
  }
  const lines: string[] = [`# TomoAI: ${prompt.trim()}`];
  const size = parseSize(text, 0);
  const stories = parseStories(text);
  const isGlass = text.includes("glass");

  /* Parametric arch bridge: deck + piers + stepped parabolic arch ribs. */
  if (text.includes("bridge")) {
    const span = size || 32;
    const deckZ = Math.max(4, span * 0.22);
    lines.push(`# parametric arch bridge — span ${fmt(span)}`);
    lines.push(box(span, 5, 1, 0, 0, deckZ));
    for (const frac of [-0.38, 0, 0.38]) {
      lines.push(cylinder(1, deckZ, span * frac, 0, deckZ / 2));
    }
    const ribs = 9;
    for (let i = 0; i <= ribs; i += 1) {
      const t = i / ribs;
      const x = -span / 2 + span * t;
      const archZ = deckZ + 1 + span * 0.3 * Math.sin(Math.PI * t);
      const segW = (span / ribs) * 0.92;
      for (const side of [-2.2, 2.2]) {
        lines.push(box(segW, 0.6, 0.6, x, side, archZ));
      }
      if (i % 2 === 0 && i > 0 && i < ribs) {
        for (const side of [-2.2, 2.2]) {
          lines.push(cylinder(0.18, Math.max(0.5, archZ - deckZ), x, side, (archZ + deckZ) / 2));
        }
      }
    }
    lines.push("Concept");
    return lines;
  }

  /* Twisted tower / glass pavilion: stacked slabs, each rotated a step further. */
  if (text.includes("twist")) {
    const w = size || 12;
    const floors = stories ?? (text.includes("tower") ? 6 : 4);
    const floorH = 3;
    lines.push(`# twisted glass pavilion/tower — ${floors} slabs, +12° per floor`);
    for (let i = 0; i < floors; i += 1) {
      const cz = floorH / 2 + i * (floorH + 0.4);
      lines.push(box(w, w * 0.8, floorH, 0, 0, cz));
      if (isGlass && i === 0) {
        lines.push("SetMaterial r=0.65 g=0.82 b=0.94 opacity=0.4 roughness=0.12 metalness=0");
      }
      if (i > 0) {
        lines.push(`Rotate Angle=${i * 12} Center=0,0,${fmt(cz)} Axis=0,0,1`);
      }
    }
    const topZ = floors * (floorH + 0.4) + 1.2;
    lines.push(cylinder(w * 0.22, 2.4, 0, 0, topZ));
    lines.push("Concept");
    return lines;
  }

  /* Slab building: repeated floors + roof slab + corner columns. */
  if (text.includes("building") || text.includes("slab") || stories !== null || text.includes("tower")) {
    const w = size || 20;
    const d = w * 0.62;
    const floors = stories ?? 3;
    const floorH = 3.2;
    lines.push(`# ${floors}-story slab building — footprint ${fmt(w)} × ${fmt(d)}`);
    for (let i = 0; i < floors; i += 1) {
      lines.push(box(w, d, floorH, 0, 0, floorH / 2 + i * floorH));
    }
    const totalH = floors * floorH;
    lines.push(box(w + 1.2, d + 1.2, 0.5, 0, 0, totalH + 0.25));
    for (const sx of [-1, 1]) {
      for (const sy of [-1, 1]) {
        lines.push(cylinder(0.45, totalH, sx * (w / 2 - 0.6), sy * (d / 2 - 0.6), totalH / 2));
      }
    }
    if (isGlass) {
      lines.push("# glass: run SetMaterial opacity=… on the slabs, or switch to Rendered, for glazing.");
    }
    lines.push("Concept");
    return lines;
  }

  if (text.includes("sphere") || text.includes("ball") || text.includes("dome")) {
    const r = (size || 10) / 2;
    lines.push(`# sphere/dome — radius ${fmt(r)}`);
    lines.push(cylinder(r * 1.15, 1.2, 0, 0, 0.6));
    lines.push(`Sphere Radius=${fmt(r)} Center=0,0,${fmt(r + 1)}`);
    if (isGlass) lines.push("SetMaterial r=0.65 g=0.82 b=0.94 opacity=0.45 roughness=0.12 metalness=0");
    lines.push("Concept");
    return lines;
  }

  if (text.includes("arch")) {
    const span = size || 18;
    const ribs = 8;
    lines.push(`# parametric arch — span ${fmt(span)}`);
    for (let i = 0; i <= ribs; i += 1) {
      const t = i / ribs;
      const x = -span / 2 + span * t;
      const z = 1 + span * 0.38 * Math.sin(Math.PI * t);
      lines.push(box((span / ribs) * 0.92, 1.2, 0.9, x, 0, z));
    }
    lines.push("Concept");
    return lines;
  }

  if (text.includes("pavilion") || text.includes("house") || text.includes("home") || text.includes("cabin")) {
    const w = size || 12;
    lines.push("# pavilion/house — glazed box, columns and a cone roof");
    lines.push(box(w, w * 0.75, 3.4, 0, 0, 1.7));
    if (isGlass) lines.push("SetMaterial r=0.65 g=0.82 b=0.94 opacity=0.4 roughness=0.12 metalness=0");
    for (const sx of [-1, 1]) {
      for (const sy of [-1, 1]) {
        lines.push(cylinder(0.4, 3.4, sx * (w / 2 - 0.5), sy * (w * 0.375 - 0.5), 1.7));
      }
    }
    lines.push(`Cone Radius=${fmt(w * 0.72)} Height=${fmt(w * 0.35)} Center=0,0,${fmt(3.4 + (w * 0.35) / 2)}`);
    lines.push("Concept");
    return lines;
  }

  if (text.includes("cylinder") || text.includes("column")) {
    const r = (size || 8) / 2;
    const h = size ? size * 1.6 : 12;
    lines.push(`# cylinder — radius ${fmt(r)}`);
    lines.push(cylinder(r, h, 0, 0, h / 2));
    lines.push("Concept");
    return lines;
  }

  /* Generic fallback: a single mass sized from the prompt. */
  const w = size || 10;
  lines.push("# massing block — edit the script below, then Run");
  lines.push(box(w, w * 0.8, w * 0.6, 0, 0, (w * 0.6) / 2));
  lines.push("Concept");
  return lines;
}

/**
 * Public API kept for full backwards compatibility: TOMO AI plans locally
 * over the built-in MikiRhino-style skills (deterministic, zero API key).
 */
function localPlanScript(prompt:string, plan:ReturnType<typeof planTomoAiLocal>):string[] {
  if (asksToMove(prompt) || plan.needsDrawingInput || plan.needsBoxDimensions) return [];
  return plan.commands;
}
export function generateTomoAIScript(prompt: string): string[] {
  return localPlanScript(prompt,planTomoAiLocal(prompt,BUILTIN_TOMO_SKILLS));
}

/* ------------------------------------------------------------------ */
/* Q-14B: 12 Rhino 9 architectural templates (3 per category).         */
/* One click populates the prompt + editable script and runs it.      */
/* ------------------------------------------------------------------ */

export const TOMO_AI_TEMPLATE_CATEGORIES = [
  "Architecture",
  "SubD",
  "Drafting",
  "Analysis",
] as const;

export type TomoAITemplateCategory = (typeof TOMO_AI_TEMPLATE_CATEGORIES)[number];

export interface TomoAITemplate {
  id: string;
  title: string;
  category: TomoAITemplateCategory;
  prompt: string;
  script: string[];
}

export const TOMO_AI_TEMPLATES: TomoAITemplate[] = [
  /* ---- Architecture ---- */
  {
    id: "arch-twisted-tower",
    title: "Twisted Tower",
    category: "Architecture",
    prompt: "12m twisted glass tower, 8 floors",
    script: [
      "# Twisted tower — stacked slabs rotating 10° per floor",
      box(12, 9.6, 3.2, 0, 0, 1.6),
      "SetMaterial r=0.65 g=0.82 b=0.94 opacity=0.45 roughness=0.12 metalness=0",
      box(12, 9.6, 3.2, 0, 0, 5.2),
      "Rotate Angle=10 Center=0,0,5.2 Axis=0,0,1",
      box(12, 9.6, 3.2, 0, 0, 8.8),
      "Rotate Angle=20 Center=0,0,8.8 Axis=0,0,1",
      cylinder(1.2, 4, 0, 0, 13),
      "Concept",
    ],
  },
  {
    id: "arch-courtyard-house",
    title: "Courtyard House",
    category: "Architecture",
    prompt: "courtyard house 16m with flat roof slabs",
    script: [
      "# Courtyard house — four wings around an open court",
      box(16, 4, 3.4, 0, -6, 1.7),
      box(16, 4, 3.4, 0, 6, 1.7),
      box(4, 16, 3.4, -6, 0, 1.7),
      box(4, 16, 3.4, 6, 0, 1.7),
      box(17, 5, 0.4, 0, -6, 3.6),
      box(17, 5, 0.4, 0, 6, 3.6),
      "Concept",
    ],
  },
  {
    id: "arch-ribbed-pavilion",
    title: "Ribbed Pavilion",
    category: "Architecture",
    prompt: "ribbed pavilion 18m span with arched ribs",
    script: [
      "# Ribbed pavilion — deck, columns and stepped arch ribs",
      box(20, 12, 0.5, 0, 0, 0.25),
      cylinder(0.4, 4, -8, -4, 2.5),
      cylinder(0.4, 4, 8, -4, 2.5),
      cylinder(0.4, 4, -8, 4, 2.5),
      cylinder(0.4, 4, 8, 4, 2.5),
      box(3.4, 0.5, 0.5, -6, 0, 5.2),
      box(3.4, 0.5, 0.5, 0, 0, 6.4),
      box(3.4, 0.5, 0.5, 6, 0, 5.2),
      "Concept",
    ],
  },
  /* ---- SubD ---- */
  {
    id: "subd-organic-lounger",
    title: "SubD Organic Lounger",
    category: "SubD",
    prompt: "smooth SubD lounger form from a subdivided box",
    script: [
      "# SubD organic lounger — cage, smooth toggle, NURBS conversion",
      "SubDBox Width=6 Depth=2.4 Height=1.2 Center=0,0,1.2",
      "SubDTab",
      "SoftEdit",
      "SubDReflect",
      "ToNURBS",
      "Concept",
    ],
  },
  {
    id: "subd-sphere-knot",
    title: "SubD Sphere Cluster",
    category: "SubD",
    prompt: "three smooth SubD spheres as a canopy cluster",
    script: [
      "# SubD sphere cluster — overlapping smooth canopy masses",
      "SubDSphere Radius=2.5 Center=-3,0,3",
      "SubDSphere Radius=2 Center=2.5,1,4",
      "SubDSphere Radius=1.6 Center=0.5,-2,5.5",
      "SubDTab",
      "Concept",
    ],
  },
  {
    id: "subd-torus-ring",
    title: "SubD Torus Ring",
    category: "SubD",
    prompt: "SubD torus ring pavilion canopy",
    script: [
      "# SubD torus ring — smooth canopy over a cylindrical drum",
      "SubDTorus MajorRadius=6 MinorRadius=1.4 Center=0,0,5",
      cylinder(4.5, 5, 0, 0, 2.5),
      "SubDCylinder Radius=1 Height=3 Center=8,0,1.5",
      "SubDTab",
      "Concept",
    ],
  },
  /* ---- Drafting ---- */
  {
    id: "draft-plan-elevation",
    title: "Plan + Elevation Set",
    category: "Drafting",
    prompt: "drafting set: building massing with Make2D projections",
    script: [
      "# Drafting set — massing, then 2D projections",
      box(14, 9, 6.4, 0, 0, 3.2),
      box(15, 10, 0.4, 0, 0, 6.6),
      cylinder(0.45, 6.4, -6.2, -3.7, 3.2),
      cylinder(0.45, 6.4, 6.2, 3.7, 3.2),
      "Make2D View=Top",
      "Make2D View=Front",
      "Concept",
    ],
  },
  {
    id: "draft-section-pier",
    title: "Section Through Pier",
    category: "Drafting",
    prompt: "sectioned pier hall with contour drafting lines",
    script: [
      "# Section study — pier bay cut by drafting projections",
      box(3, 3, 10, 0, 0, 5),
      box(12, 8, 0.6, 0, 0, 10.3),
      cylinder(0.5, 10, -5, -3, 5),
      cylinder(0.5, 10, 5, 3, 5),
      "Make2D View=Right",
      "Make2D View=Perspective",
      "Concept",
    ],
  },
  {
    id: "draft-facade-grid",
    title: "Facade Grid Drawing",
    category: "Drafting",
    prompt: "curtain-wall facade grid ready for Make2D linework",
    script: [
      "# Facade grid — slab stack with column rhythm for drawings",
      box(18, 0.6, 10, 0, 0, 5),
      box(19, 2, 0.4, 0, 0, 10.2),
      cylinder(0.35, 10, -8, 0, 5),
      cylinder(0.35, 10, -4, 0, 5),
      cylinder(0.35, 10, 0, 0, 5),
      cylinder(0.35, 10, 4, 0, 5),
      cylinder(0.35, 10, 8, 0, 5),
      "Make2D View=Front",
      "Concept",
    ],
  },
  /* ---- Analysis ---- */
  {
    id: "analysis-tower-massing",
    title: "Tower Massing Audit",
    category: "Analysis",
    prompt: "analyze a tower massing volume and footprint area",
    script: [
      "# Analysis — tower massing with volume/area/BBox audit",
      box(14, 10, 24, 0, 0, 12),
      box(16, 12, 1, 0, 0, 24.5),
      "Volume",
      "Area",
      "BoundingBox",
      "Concept",
    ],
  },
  {
    id: "analysis-dome-shell",
    title: "Dome Shell Check",
    category: "Analysis",
    prompt: "glass dome shell with area and volume checks",
    script: [
      "# Analysis — dome shell quantities",
      cylinder(9, 1.2, 0, 0, 0.6),
      `Sphere Radius=8 Center=0,0,9`,
      "SetMaterial r=0.65 g=0.82 b=0.94 opacity=0.45 roughness=0.12 metalness=0",
      "Area",
      "Volume",
      "BoundingBox",
      "Concept",
    ],
  },
  {
    id: "analysis-bridge-span",
    title: "Bridge Span Audit",
    category: "Analysis",
    prompt: "parametric arch bridge with span audit commands",
    script: [
      "# Analysis — bridge deck/piers quantity takeoff",
      box(32, 5, 1, 0, 0, 7),
      cylinder(1, 7, -12, 0, 3.5),
      cylinder(1, 7, 0, 0, 3.5),
      cylinder(1, 7, 12, 0, 3.5),
      box(4, 0.6, 0.6, -8, -2.2, 12),
      box(4, 0.6, 0.6, 0, 2.2, 14),
      box(4, 0.6, 0.6, 8, -2.2, 12),
      "Volume",
      "Area",
      "Concept",
    ],
  },
];

const panelStyle: CSSProperties = {
  position: "fixed",
  right: 14,
  bottom: 64,
  width: 360,
  maxWidth: "calc(100vw - 28px)",
  zIndex: 80,
  display: "flex",
  flexDirection: "column",
  borderRadius: 12,
  border: "1px solid rgba(255,255,255,0.14)",
  background: "linear-gradient(180deg, #26303e, #161d27)",
  boxShadow: "0 22px 55px rgba(0,0,0,0.55)",
  overflow: "hidden",
  color: "#e6edf3",
  fontFamily: "var(--sans)",
};

const headerBtnStyle: CSSProperties = {
  display: "inline-grid",
  placeItems: "center",
  width: 26,
  height: 26,
  borderRadius: 7,
  border: "1px solid transparent",
  background: "transparent",
  color: "#9fb0c3",
  cursor: "pointer",
  flex: "none",
};

const inputStyle: CSSProperties = {
  width: "100%",
  boxSizing: "border-box",
  borderRadius: 8,
  border: "1px solid rgba(255,255,255,0.14)",
  background: "#0e1319",
  color: "#f2f6fb",
  fontSize: 12.5,
  padding: "8px 10px",
  outline: "none",
  resize: "vertical",
};

/* ------------------------------------------------------------------ */
/* Wave P-4D: TOMO AI · 图谋智能 (BYOK + MikiRhino SKILL.md import).   */
/* ------------------------------------------------------------------ */

const sectionTitleStyle: CSSProperties = {
  fontSize: 11,
  fontWeight: 700,
  letterSpacing: "0.04em",
  color: "#9fc4e8",
  textTransform: "uppercase",
};

const chipStyle: CSSProperties = {
  padding: "4px 9px",
  borderRadius: 999,
  border: "1px solid rgba(255,255,255,0.16)",
  background: "#22303f",
  color: "#bfe3ff",
  fontSize: 11,
  cursor: "pointer",
  fontFamily: "var(--sans)",
};

const smallBtnStyle: CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  gap: 4,
  padding: "4px 9px",
  borderRadius: 7,
  border: "1px solid rgba(143,208,255,0.4)",
  background: "#22303f",
  color: "#bfe3ff",
  fontSize: 11,
  fontWeight: 600,
  cursor: "pointer",
  fontFamily: "var(--sans)",
};

const skillCardStyle: CSSProperties = {
  display: "flex",
  alignItems: "center",
  gap: 6,
  textAlign: "left",
  padding: "6px 8px",
  borderRadius: 8,
  border: "1px solid rgba(255,255,255,0.13)",
  background: "#1b2836",
  color: "#dbeafe",
  fontSize: 12,
  cursor: "pointer",
  fontFamily: "var(--sans)",
};

const categoryChipStyle: CSSProperties = {
  flex: "none",
  padding: "1px 7px",
  borderRadius: 999,
  background: "#27384c",
  color: "#8fd0ff",
  fontSize: 10,
  fontWeight: 700,
};

const iconBtnStyle: CSSProperties = {
  flex: "none",
  display: "inline-grid",
  placeItems: "center",
  width: 22,
  height: 22,
  borderRadius: 6,
  border: "1px solid transparent",
  background: "transparent",
  color: "#9fb0c3",
  cursor: "pointer",
};

const runBtnStyle: CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  gap: 5,
  padding: "6px 13px",
  borderRadius: 7,
  border: "1px solid rgba(126,211,160,0.5)",
  background: "linear-gradient(180deg, #1f5c3a, #17452c)",
  color: "#c9f5da",
  fontSize: 12,
  fontWeight: 700,
  cursor: "pointer",
  fontFamily: "var(--sans)",
};

const planBtnStyle: CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  gap: 5,
  padding: "6px 11px",
  borderRadius: 7,
  border: "1px solid rgba(255,255,255,0.16)",
  background: "#27384c",
  color: "#bfe3ff",
  fontSize: 12,
  fontWeight: 600,
  cursor: "pointer",
  fontFamily: "var(--sans)",
};

const secondaryBtnStyle: CSSProperties = {
  display: "inline-flex",
  alignItems: "center",
  gap: 5,
  padding: "6px 10px",
  borderRadius: 7,
  border: "1px solid rgba(255,255,255,0.16)",
  background: "transparent",
  color: "#c8d6e5",
  fontSize: 12,
  cursor: "pointer",
  fontFamily: "var(--sans)",
};

const clearBtnStyle: CSSProperties = {
  padding: "6px 10px",
  borderRadius: 7,
  border: "1px solid transparent",
  background: "transparent",
  color: "#9fb0c3",
  fontSize: 12,
  cursor: "pointer",
  fontFamily: "var(--sans)",
};

const fieldLabelStyle: CSSProperties = {
  display: "flex",
  flexDirection: "column",
  gap: 3,
  fontSize: 10.5,
  color: "#9fc4e8",
  fontWeight: 600,
};

type SkillFilterId = "all" | "architecture" | "urban" | "analysis" | "render";

const SKILL_FILTERS: {
  id: SkillFilterId;
  zh: string;
  en: string;
  categories: TomoSkill["category"][];
}[] = [
  { id: "all", zh: "全部", en: "All", categories: [] },
  { id: "architecture", zh: "建筑", en: "Architecture", categories: ["architecture", "parametric"] },
  { id: "urban", zh: "城市", en: "Urban", categories: ["urban"] },
  { id: "analysis", zh: "科研分析", en: "Research", categories: ["analysis"] },
  { id: "render", zh: "出图", en: "Drawing", categories: ["render", "drafting"] },
];

const SKILL_CATEGORY_LABELS: Record<TomoSkill["category"], { zh: string; en: string }> = {
  architecture: { zh: "建筑", en: "Architecture" },
  urban: { zh: "城市", en: "Urban" },
  parametric: { zh: "参数化", en: "Parametric" },
  analysis: { zh: "科研分析", en: "Analysis" },
  drafting: { zh: "制图", en: "Drafting" },
  render: { zh: "出图", en: "Render" },
  custom: { zh: "自定义", en: "Custom" },
};

const providerPillStyle = (active: boolean): CSSProperties => ({
  display: "inline-flex",
  alignItems: "center",
  gap: 4,
  padding: "3px 8px",
  borderRadius: 999,
  border: active ? "1px solid rgba(143,208,255,0.8)" : "1px solid rgba(143,208,255,0.35)",
  background: active ? "#274a66" : "rgba(20,35,50,0.6)",
  color: "#bfe3ff",
  fontSize: 10.5,
  fontWeight: 700,
  cursor: "pointer",
  fontFamily: "var(--sans)",
  whiteSpace: "nowrap",
});

const tabStyle = (active: boolean): CSSProperties => ({
  flex: 1,
  padding: "5px 8px",
  borderRadius: 7,
  border: "none",
  background: active ? "#27384c" : "transparent",
  color: active ? "#dbeafe" : "#8fa6bc",
  fontSize: 11.5,
  fontWeight: active ? 700 : 500,
  cursor: "pointer",
  fontFamily: "var(--sans)",
});

const drawerStyle: CSSProperties = {
  display: "flex",
  flexDirection: "column",
  gap: 6,
  padding: "8px 10px 10px",
  borderBottom: "1px solid rgba(0,0,0,0.45)",
  background: "rgba(10,15,21,0.55)",
};

export function TomoAIPanel({
  open,
  onClose,
  onRunCommand,
  prepareExactBoxV2,exactProjectLocked,
  readExactExtrudeSelection,
  prepareExactExtrusion,
  isCurrentProject,
  language = "en",
  promptSignal = null,
  selectedCount = 0,
  measurementCounts,
  elevationMeshes,
  courtyardPair,
  selectedOutline,
  eligibleBlock = null,
  exactOnlyPilot = false,
  prepareMove,
  prepareDrawing,
  drawingSheetReader,
}: TomoAIPanelProps): JSX.Element | null {
  const zh = language === "zh-CN";
  const automaticSheetPreview = !!drawingSheetReader || import.meta.env.VITE_TOMO_AUTOMATIC_SHEET_READOUT === "1";

  /* ---- TOMO AI · 图谋智能 state (BYOK config + MikiRhino skills) ---- */
  const [config, setConfig] = useState<TomoAiProviderConfig>(() => loadTomoAiConfig());
  const [customSkills, setCustomSkills] = useState<TomoSkill[]>(() => loadCustomTomoSkills());
  const [settingsOpen, setSettingsOpen] = useState(false);
  const [activeTab, setActiveTab] = useState<"skills" | "plan">("plan");
  const [skillFilter, setSkillFilter] = useState<SkillFilterId>("all");
  const [prompt, setPrompt] = useState("");
  const [move,setMove] = useState<MoveReceipt|null>(null);
  const [drawing,setDrawing] = useState<DrawingPreparation|null>(null);
  const [drawingHeight,setDrawingHeight] = useState("");
  const [sheetPreview,setSheetPreview] = useState<SheetPreviewLease|"loading"|null>(null);
  const liveSheetReader=useRef(drawingSheetReader);
  liveSheetReader.current=drawingSheetReader;
  const [,refreshSheetPreview] = useState(0);
  useEffect(()=>{setDrawing(null);},[prepareDrawing,open,config.provider,promptSignal]);
  useEffect(()=>()=>{if(drawing?.kind==="ready") drawing.cancel();},[drawing]);
  // Cancel on same-count reselection, project changes, provider changes
  // and close. No script text can grant or execute this capability.
  useEffect(() => {
    setMove(null);
  }, [prepareMove,open,config.provider,promptSignal]);
  useEffect(() => () => move?.cancel(),[move]);
  const creationReceipt=useRef<{operation:"extrusion";lease:AiExtrusionReceipt}|{operation:"boxV2";lease:AiExactActionV2}|null>(null);
  const pendingExactAction=useRef<AiExactActionV2|null>(null);
  type ScriptDraft={lines:string[];source:"manual"|"proposal"|"navigation"};
  const [scriptDraft,updateScript] = useState<ScriptDraft>(()=>({lines:[],source:"manual"}));
  const liveScript=useRef(scriptDraft);
  const script=scriptDraft.lines;
  const setScript=(lines:string[],source:ScriptDraft["source"]="manual")=>{
    const next={lines,source};
    liveScript.current=next;
    updateScript(next);
  };
  const [planSummary, setPlanSummary] = useState<string | null>(null);
  const [planNotes, setPlanNotes] = useState<string[]>([]);
  const [loadingPlan, setLoadingPlan] = useState(false);
  const [collapsed, setCollapsed] = useState(false);
  const [status, setStatus] = useState<string | null>(null);
  const lastSignalSeqRef = useRef<number | null>(null);
  const fileInputRef = useRef<HTMLInputElement | null>(null);
  const planRequestGateRef = useRef(createPlanRequestGate());
  const planRequestGate = planRequestGateRef.current;
  /** Abandon any in-flight plan so a late provider result cannot overwrite
   *  newer user intent; clearing loading here lets a new generation start. */
  const discardExactCreation = () => {
    pendingExactAction.current?.cancel();
    pendingExactAction.current=null;
    if(!creationReceipt.current) return;
    creationReceipt.current.lease.cancel();
    creationReceipt.current=null;
    setScript([]);
    setPlanNotes([]);
  };
  const invalidatePendingPlan = () => {
    discardExactCreation();
    move?.cancel();
    setMove(null);
    if(drawing?.kind==="ready") drawing.cancel();
    setDrawing(null);
    setDrawingHeight("");
    setSheetPreview(null);
    planRequestGate.invalidate();
    setLoadingPlan(false);
  };
  const hasRunnableScript = (scriptDraft.source!=="proposal" || !!creationReceipt.current) && script.some((line) => {
    const trimmed = line.trim();
    return trimmed.length > 0 && !trimmed.startsWith("#");
  });
  const canGeneratePlan = prompt.trim().length > 0;

  const bounds = useMemo(() => open && elevationMeshes ? selectionElevation(elevationMeshes) : null, [open, elevationMeshes]);
  const courtyard = useMemo(() => open && courtyardPair ? courtyardReading(courtyardPair) : null, [open, courtyardPair]);
  const outline = useMemo(() => open && selectedOutline ? measureOutline(selectedOutline) : null, [open, selectedOutline]);
  const allSkills = useMemo(() => [...BUILTIN_TOMO_SKILLS, ...customSkills], [customSkills]);
  const providerMeta = TOMO_AI_PROVIDERS[config.provider] ?? TOMO_AI_PROVIDERS.local;
  const providerLabel = zh ? providerMeta.labelZh : providerMeta.labelEn;

  const filteredSkills = allSkills.filter((skill) => {
    if (skillFilter === "all") return true;
    const filter = SKILL_FILTERS.find((f) => f.id === skillFilter);
    return filter ? filter.categories.includes(skill.category) : true;
  });

  const startDrawingSheetPreview = async () => {
    clearPlan();
    const reader=drawingSheetReader;
    const requestId=planRequestGate.begin(()=> liveSheetReader.current===reader && isCurrentProject?.()!==false);
    setSheetPreview("loading");
    // An unavailable/failed adapter is not a reason to use a hosted planner.
    const preview=await loadSheetPreview(reader).catch(()=>loadSheetPreview());
    if(planRequestGate.isCurrent(requestId)) setSheetPreview(preview);
  };

  const previewExplicitBox = (text:string) => {
    const exact=planLocalAiExactBoxV2(text);
    if(exact.kind==="unhandled") return false;
    if(exact.kind!=="ready") {
      setStatus(exact.kind==="needsDimensions" && exact.reason==="non-positive"
        ? (zh?"长方体的宽、进深和高都必须大于 0。":"Box width, depth and height must each be greater than zero.")
        : (zh?"请提供三个带单位的尺寸。":"Enter all three dimensions with units."));
      return true;
    }
    const action=prepareExactBoxV2?.(exact.metres);
    if(!action) {
      setStatus(zh?"当前无法预览精确长方体，未创建模型。":"Exact Box is unavailable for this preview. No model was created.");
      return true;
    }
    creationReceipt.current={operation:"boxV2",lease:action};
    setScript([exact.commandLine],"proposal");
    setPlanSummary(zh?"精确长方体":"Exact Box");
    setPlanNotes([tokenUsageNote(localUsage,zh)]);
    setStatus(null);
    return true;
  };

  const previewExplicitExtrusion = (text:string) => {
    const intent=readSelectedExtrudeIntent(text);
    if(intent.kind==="not-extrude") return false;
    // All recognized extrusion requests stay local, including incomplete ones.
    clearPlan();
    if(intent.kind==="clarify") {
      setStatus(zh ? "请明确世界 Z 方向带正负号的米制高度，例如 +0.15 米。"
        : "Specify a signed world Z length in metres, for example +0.15 m.");
      return true;
    }
    if(!readExactExtrudeSelection || !prepareExactExtrusion) {
      setStatus(zh ? "当前无法预览精确挤出，未创建模型。":"Exact extrusion is unavailable for this preview. No model was created.");
      return true;
    }
    const bound=bindSelectedExtrude(text,readExactExtrudeSelection());
    if(bound.kind!=="bound") {
      setStatus(zh ? "请只选一条可编辑、水平、闭合的直边轮廓。"
        : "Select exactly one visible, unlocked, closed horizontal straight-edged profile.");
      return true;
    }
    const id=planRequestGate.begin(isCurrentProject);
    setLoadingPlan(true);
    void (async()=>{
      let lease:AiExtrusionReceipt|null=null;
      try { lease=await prepareExactExtrusion(bound.request); }
      catch { /* Rust or the live document rejected the candidate. */ }
      if(!planRequestGate.isCurrent(id)) {lease?.cancel();return;}
      if(!stillCurrent(bound,readExactExtrudeSelection())) {lease?.cancel();lease=null;}
      setLoadingPlan(false);
      if(!lease) {
        setStatus(zh ? "轮廓未通过验证或预览已失效，未创建模型。"
          : "The source could not be verified or the preview expired. No solid was created.");
        return;
      }
      creationReceipt.current={operation:"extrusion",lease};
      const height=bound.request.height;
      const signed=height>0 ? `+${height}` : String(height);
      setScript([`ExtrudeCrv Height=${signed} Solid=Yes`],"proposal");
      setPlanSummary(zh ? "精确挤出，世界 Z 轴":"Exact extrusion along world Z");
      setPlanNotes([`${signed} m`,tokenUsageNote(localUsage,zh)]);
    })();
    return true;
  };

  const refuseExactPilotMove=()=>setStatus(zh
    ? "精确 AI 试点暂不支持移动对象或图块，未修改工程。"
    : "Moving objects or blocks is not supported in the exact AI pilot. No change was made.");

  // The only registered writable exact AI action here is the typed V2 Box.
  // It never uses the ordinary planner or the command script interpreter.
  const handleLockedProjectIntent = (boxPrompt?: string) => {
    if (!exactProjectLocked?.()) return false;
    clearPlan();
    if (boxPrompt !== undefined && previewExplicitBox(boxPrompt)) return true;
    setStatus(zh
      ? "当前精确工程无法使用原生 AI 规划，未应用任何方案。"
      : "Native AI planning is unavailable for this exact project. No plan was applied.");
    return true;
  };

  /* `TomoAI Prompt="…"` (command line / aliases AI, Tomo3DAI). */
  useEffect(() => {
    if (!promptSignal || promptSignal.seq === lastSignalSeqRef.current || isCurrentProject?.() === false) return;
    lastSignalSeqRef.current = promptSignal.seq;
    discardExactCreation();
    planRequestGate.invalidate();
    setLoadingPlan(false);
    if (promptSignal.prompt.trim() && automaticSheetPreview && isAutomaticSheetWish(promptSignal.prompt)) {
      setPrompt(promptSignal.prompt);
      void startDrawingSheetPreview();
    } else if (promptSignal.prompt.trim() && handleLockedProjectIntent(promptSignal.prompt)) {
      setPrompt(promptSignal.prompt);
    } else if (promptSignal.prompt.trim() &&
        (previewExplicitExtrusion(promptSignal.prompt) || previewExplicitBox(promptSignal.prompt))) {
      setPrompt(promptSignal.prompt);
      setSheetPreview(null);
    } else if (exactOnlyPilot && asksToMove(promptSignal.prompt)) {
      clearPlan();
      setPrompt(promptSignal.prompt);
      refuseExactPilotMove();
    } else if (promptSignal.prompt.trim()) {
      setSheetPreview(null);
      const plan=planTomoAiLocal(promptSignal.prompt,BUILTIN_TOMO_SKILLS);
      setPrompt(promptSignal.prompt);
      setScript(localPlanScript(promptSignal.prompt,plan),"proposal");
      setPlanSummary(null);
      setPlanNotes([tokenUsageNote(localUsage, zh)]);
      const drawingNotice=drawingInputNotice(promptSignal.prompt,zh);
      const localCandidate=drawingNotice && prepareDrawing && usesLocalDrawingCandidate(promptSignal.prompt);
      if(localCandidate){
        setDrawingHeight("");
        setDrawing(prepareDrawing(""));
      }
      setStatus(localCandidate ? null : drawingNotice ??
        (!plan.commands.length ? plan.summary : null) ??
        (asksToMove(promptSignal.prompt) ? moveHelpFor(promptSignal.prompt) : zh ? "已按指令生成脚本 — 点击 Run 执行。" : "Script generated from command — press Run to execute."));
    }
    // Surface the generated preview for a new AI command invocation.
    setActiveTab("plan");
    setCollapsed(false);
    setSettingsOpen(false);
  }, [promptSignal, zh, planRequestGate,prepareDrawing,drawingSheetReader,automaticSheetPreview,exactOnlyPilot,exactProjectLocked,isCurrentProject]);

  /* Panel close abandons in-flight work so a delayed result cannot
     overwrite edits made after reopening. */
  useEffect(() => {
    if (!open) {
      discardExactCreation();
      planRequestGate.invalidate();
      setSheetPreview(null);
      setLoadingPlan(false);
    }
  }, [open, planRequestGate]);

  useEffect(() => () => {pendingExactAction.current?.cancel();planRequestGate.invalidate();}, [planRequestGate]);
  const sheetReaderRef=useRef(drawingSheetReader);
  useEffect(() => {
    if (sheetReaderRef.current === drawingSheetReader) return;
    sheetReaderRef.current=drawingSheetReader;
    // Do not invalidate an unrelated edit / provider plan.
    if(sheetPreview) {
      planRequestGate.invalidate();
      setSheetPreview(null);
    }
  },[drawingSheetReader,sheetPreview,planRequestGate]);

  const runLines = (lines: string[]) => {
    const runnable = lines.map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));
    let count = 0;
    for (const line of runnable) {
      if (onRunCommand(line) === false) return { count, stale: true };
      count++;
    }
    return { count, stale: false };
  };

  // Bind Run to the reviewed receipt from this render. React can batch the
  // script reset, so an old click must not reinterpret its text as a macro.
  const reviewedCreation=creationReceipt.current;
  const runScript = () => {
    if (move || sheetPreview || liveScript.current!==scriptDraft) return;
    if (reviewedCreation) {
      if (reviewedCreation!==creationReceipt.current) return;
      if(reviewedCreation.operation!=="boxV2"&&exactProjectLocked?.()){
        clearPlan();
        setStatus(zh?"此预览不属于当前精确工程。":"This preview does not belong to the current exact project.");
        return;
      }
      creationReceipt.current=null;
      clearPlan();
      if(reviewedCreation.operation==="boxV2"){
        const emptyDraft=liveScript.current,action=reviewedCreation.lease;
        pendingExactAction.current=action;
        setStatus(zh?"正在创建精确长方体…":"Creating exact Box…");
        void action.confirm().then(result=>{
          if(pendingExactAction.current!==action)return;
          pendingExactAction.current=null;
          if(liveScript.current!==emptyDraft||isCurrentProject?.()===false)return;
          setStatus(result==="published"?(zh?"已创建精确长方体，可撤销。":"Exact Box created. Undo is available.")
            :result==="expired"?(zh?"此精确方案已失效。请根据当前工程重新生成方案。":"This exact plan expired. Generate a new plan for the current project.")
            :result==="unconfirmed"?(zh?"无法确认内核写入，请检查当前模型后再试。":"Kernel commit could not be confirmed. Check the model before retrying.")
            :(zh?"未确认创建长方体，请重新规划。":"No Box creation confirmed. Plan again."));
        });
        return;
      }
      const applied=reviewedCreation.lease.confirm();
      setStatus(applied ? (zh ? "已创建精确挤出体，可撤销。" : "Exact extrusion created. Undo is available.")
        : (zh ? "挤出预览已失效，未创建实体。" : "Extrusion preview expired. No solid was created."));
      return;
    }
    if(scriptDraft.source==="proposal") return;
    if(exactProjectLocked?.()){
      setStatus(zh?"精确工程不能运行手动 AI 脚本。请使用受支持的精确操作。":"Manual AI scripts are unavailable in an exact project. Use a supported exact action.");
      return;
    }
    invalidatePendingPlan();
    const { count, stale } = runLines(script);
    if (stale) {
      setStatus(zh ? "工程已切换，不再提交旧计划的命令。请重新规划。" : "Project changed. Old plan commands are no longer submitted. Plan again.");
      return;
    }
    setStatus(
      count > 0
        ? zh
          ? `已提交 ${count} 条命令，请在命令栏核对结果。`
          : `Submitted ${count} command(s). Check results in the command bar.`
        : zh
          ? "脚本为空 — 先描述或粘贴命令。"
          : "Script is empty — describe a form or paste commands first.",
    );
  };

  const undo = () => {
    invalidatePendingPlan();
    const sent = onRunCommand("Undo") !== false;
    setStatus(sent
      ? (zh ? "已请求撤销，请在命令栏核对结果。" : "Undo requested. Check the command bar for the result.")
      : (zh ? "工程已切换，未提交撤销。" : "Project changed. No undo was submitted."));
  };

  const clearPlan = () => {
    invalidatePendingPlan();
    setScript([]);
    setPlanSummary(null);
    setPlanNotes([]);
    setStatus(null);
  };

  useEffect(() => {
    if (!open || typeof window === "undefined" || typeof window.addEventListener !== "function") return;
    const cancelBox = (event:KeyboardEvent) => {
      if (event.isComposing || event.keyCode === 229) return;
      if (event.key==="Escape" && (creationReceipt.current?.operation==="boxV2" || pendingExactAction.current)) {
        event.preventDefault();
        event.stopPropagation();
        clearPlan();
      }
    };
    window.addEventListener("keydown",cancelBox,true);
    return () => window.removeEventListener("keydown",cancelBox,true);
  }, [open]);

  /** Click a skill card → instantly populate the preview plan + script. */
  const applySkill = (skill: TomoSkill) => {
    if (handleLockedProjectIntent()) {
      setActiveTab("plan");
      return;
    }
    invalidatePendingPlan();
    setPrompt(zh ? skill.titleZh || skill.name : skill.titleEn || skill.name);
    setScript(skill.commands,"proposal");
    setPlanSummary(`${skill.titleZh} · ${skill.titleEn}`);
    setPlanNotes([...(skill.instructions ? [skill.instructions.slice(0, 280)] : []), tokenUsageNote(localUsage, zh)]);
    setActiveTab("plan");
    setStatus(
      zh
        ? `已载入技能「${skill.titleZh || skill.name}」的预览计划。`
        : `Loaded preview plan for “${skill.titleEn || skill.name}”.`,
    );
  };

  const [rise, setRise] = useState("450");
  const hint = measurementCounts && measurementHint(measurementCounts.meshes, measurementCounts.curves, zh,
    bounds ? undefined : elevationMeshes ? "invalid" :
      eligibleBlock !== null && selectedCount > 0 ? "block" : "unsupported");
  const elevationPrompt = (mm: string) => zh
    ? `将选中图块沿 Z 轴移动 ${mm} mm`
    : `Move the selected block by ${mm} mm along Z`;
  const previewMove = (text: string) => {
    if (isCurrentProject?.() === false) return;
    setPrompt(text);
    if (handleLockedProjectIntent()) return;
    clearPlan();
    if(exactOnlyPilot) {refuseExactPilotMove();return;}
    const receipt = prepareMove?.(text);
    if (receipt) {
      setMove(receipt);
      return;
    }
    const note = moveHelpFor(text);
    setPlanNotes([note !== moveHelp ? note : zh
      ? "请选中一个可编辑的独立网格，或完整选中一个网格图块。例：将选中对象沿 Z 轴移动 450 mm。"
      : "Select one editable independent mesh or one complete mesh block. Example: Move the selected object by 450 mm along Z."]);
  };

  const reviewLocalPlan = async () => {
    if (loadingPlan || !prompt.trim() || isCurrentProject?.() === false ||
        creationReceipt.current || pendingExactAction.current || move || drawing || sheetPreview) return;
    clearPlan();
    setScript([], "proposal");
    // An abandoned project's result must be dropped, but the latest request
    // still owns the spinner until it settles or the panel invalidates it.
    const id = planRequestGate.begin();
    const current = () => planRequestGate.isCurrent(id) && isCurrentProject?.() !== false;
    setLoadingPlan(true);
    setPlanSummary(zh ? "TOMOAI 本地只读" : "TOMOAI read-only");
    try {
      const note = await desktopReview(prompt, "panel-" + id, zh);
      if (!current()) return;
      setPlanNotes([note]);
      setStatus(zh ? "仅规划，未读取选集，未生成预览或写入工程。" :
        "Plan only. No selection read, preview or project change.");
    } catch {
      if (current())
        setStatus(zh ? "本地规划未完成。请检查输入和规划器版本。未修改工程。" :
          "Local planning failed. Check the input and planner version. No changes made.");
    } finally {
      if (planRequestGate.isCurrent(id)) setLoadingPlan(false);
    }
  };

  /** BYOK plan generation with local fallback + diagnostics. */
  const generatePlan = async () => {
    if (loadingPlan || !prompt.trim() || isCurrentProject?.() === false) return;
    if (!exactProjectLocked?.() && previewExplicitExtrusion(prompt)) return;
    if (automaticSheetPreview && isAutomaticSheetWish(prompt)) {
      await startDrawingSheetPreview();
      return;
    }
    if (handleLockedProjectIntent(prompt)) return;
    const notice = drawingInputNotice(prompt, zh);
    if (notice) {
      clearPlan();
      if(prepareDrawing && usesLocalDrawingCandidate(prompt)) setDrawing(prepareDrawing(""));
      else setStatus(notice);
      return;
    }
    if (asksToMove(prompt) && (exactOnlyPilot || (config.provider === "local" && prepareMove))) {
      previewMove(prompt);
      return;
    }
    clearPlan();
    if (previewExplicitBox(prompt)) return;
    const requestId = planRequestGate.begin(isCurrentProject);
    setLoadingPlan(true);
    setPlanNotes([]);
    try {
      const plan = await generateTomoAiPlan(prompt, config, allSkills, undefined, target =>
        window.confirm(zh
          ? `向 ${target} 发送本次输入、模型、通用指令和生成参数，用于生成建模命令？如已填密钥，将用于验证。不会附带工程、场景或技能。取消则使用本地引擎。`
          : `Send this prompt, model, system instructions and generation settings to ${target} for command planning? Any entered key is used for authentication. No project, scene or skills are attached. Cancel to plan locally.`));
      if (!planRequestGate.isCurrent(requestId) || handleLockedProjectIntent()) return;
      setScript(plan.commands,"proposal");
      setPlanSummary(plan.summary);
      setPlanNotes(plan.tokenUsage ? [...plan.notes, tokenUsageNote(plan.tokenUsage, zh)] : plan.notes);
      const usedMeta = TOMO_AI_PROVIDERS[plan.providerUsed] ?? providerMeta;
      const usedLabel = zh ? usedMeta.labelZh : usedMeta.labelEn;
      setStatus(
        !plan.commands.length ? plan.summary : plan.usedFallback
          ? zh
            ? `「${usedLabel}」不可用，已回退到本地规划引擎。`
            : `${usedLabel} unavailable — fell back to the local planner.`
          : zh
            ? `已由「${usedLabel}」生成计划。`
            : `Plan generated with ${usedLabel}.`,
      );
    } catch {
      if (!planRequestGate.isCurrent(requestId) || handleLockedProjectIntent()) return;
      setStatus(
        zh
          ? "规划失败，可继续本地建模。"
          : "Planning failed. Local modeling is still available.",
      );
    } finally {
      if (planRequestGate.isCurrent(requestId)) {
        setLoadingPlan(false);
      }
    }
  };

  /** MikiRhino `SKILL.md` import (parse → persist → add to list). */
  const importSkillFile = async (event: ChangeEvent<HTMLInputElement>) => {
    const file = event.target.files?.[0];
    event.target.value = "";
    if (!file) return;
    invalidatePendingPlan();
    try {
      const markdown = await file.text();
      const skill = parseSkillMarkdown(markdown, file.name.replace(/\.(md|txt)$/i, ""));
      const next = [...customSkills.filter((s) => s.id !== skill.id), skill];
      setCustomSkills(next);
      saveCustomTomoSkills(next);
      setStatus(
        zh
          ? `已导入 TOMO AI 技能「${skill.titleZh || skill.name}」。`
          : `Imported TOMO AI skill “${skill.titleEn || skill.name}”.`,
      );
    } catch (err) {
      setStatus(
        zh
          ? `导入失败：${err instanceof Error ? err.message : String(err)}`
          : `Import failed: ${err instanceof Error ? err.message : String(err)}`,
      );
    }
  };

  const removeCustomSkill = (id: string) => {
    invalidatePendingPlan();
    const next = customSkills.filter((s) => s.id !== id);
    setCustomSkills(next);
    saveCustomTomoSkills(next);
    setStatus(zh ? "已删除导入技能。" : "Imported skill removed.");
  };

  const selectProvider = (provider: TomoAiProviderId) => {
    invalidatePendingPlan();
    setConfig(changeTomoAiConfig(config,{provider}));
  };

  const persistConfig = () => {
    invalidatePendingPlan();
    saveTomoAiConfig(config);
    setSettingsOpen(false);
    setStatus(
      zh
        ? "仅保存服务、地址和模型，不保存密钥。"
        : "Only provider, address and model are saved, not the key.",
    );
  };

  const handleClose = () => {
    invalidatePendingPlan();
    onClose();
  };

  /* Local-only shortcuts: prepare an editable script; existing Run executes it. */
  const LOCAL_SHORTCUT_PROMPTS: Record<string, { en: string; zh: string }> = {
    ZoomSelected: { en: "Zoom to selection", zh: "放大所选" },
    Isolate: { en: "Isolate selection", zh: "隔离选择" },
    Unisolate: { en: "Unisolate", zh: "取消隔离" },
    ZoomExtents: { en: "Zoom extents", zh: "缩放到全部" },
  };
  const prepareLocalScript = (commands: string[]) => {
    invalidatePendingPlan();
    for (const command of commands) {
      const text = LOCAL_SHORTCUT_PROMPTS[command];
      if (text) {
        setPrompt(zh ? text.zh : text.en);
      }
    }
    setScript(commands,"navigation");
    setPlanSummary(null);
    setPlanNotes([tokenUsageNote(localUsage, zh)]);
    setStatus(zh ? "本地脚本已准备 — 点击 Run 执行。" : "Local script ready — press Run to execute.");
  };

  if (!open) return null;

  return (
    <div
      style={{ ...panelStyle, maxHeight: "calc(100dvh - 76px)", overflowY: "auto" }}
      role="dialog"
      aria-label={zh ? "TOMO AI · 图谋智能" : "TOMO AI · Design Copilot"}
    >
      <style>{"@keyframes tomo-spin{to{transform:rotate(360deg)}}.tomo-spin{animation:tomo-spin 0.9s linear infinite}"}</style>

      {/* Header: TOMO AI · 图谋智能 + provider badge pill */}
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 6,
          padding: "8px 10px",
          background: "linear-gradient(180deg, #2f4b66, #1d2f44)",
          borderBottom: "1px solid rgba(0,0,0,0.5)",
        }}
      >
        <Sparkles size={15} style={{ color: "#8fd0ff", flex: "none" }} />
        <span
          style={{
            flex: 1,
            minWidth: 0,
            fontSize: 13,
            fontWeight: 700,
            letterSpacing: "0.02em",
            whiteSpace: "nowrap",
            overflow: "hidden",
            textOverflow: "ellipsis",
          }}
        >
          TOMO AI
          <span style={{ fontWeight: 500, fontSize: 11, color: "#9fc4e8" }}>
            {" "}
            · {zh ? "图谋智能" : "Design Copilot"}
          </span>
        </span>
        <button
          type="button"
          onClick={() => setSettingsOpen((v) => !v)}
          aria-expanded={settingsOpen}
          title={zh ? "BYOK 模型设置" : "BYOK model settings"}
          style={providerPillStyle(settingsOpen)}
        >
          <Settings2 size={11} />
          {providerLabel}
        </button>
        <button
          type="button"
          aria-label={collapsed ? (zh ? "展开" : "Expand") : zh ? "折叠" : "Collapse"}
          title={collapsed ? (zh ? "展开" : "Expand") : zh ? "折叠" : "Collapse"}
          onClick={() => setCollapsed((v) => !v)}
          style={headerBtnStyle}
        >
          {collapsed ? <ChevronDown size={15} /> : <ChevronUp size={15} />}
        </button>
        <button type="button" aria-label={zh ? "关闭" : "Close"} title={zh ? "关闭" : "Close"} onClick={handleClose} style={headerBtnStyle}>
          <X size={15} />
        </button>
      </div>

      {/* BYOK 模型设置抽屉 */}
      {settingsOpen && (
        <div style={drawerStyle}>
          <label style={fieldLabelStyle}>
            {zh ? "服务商 Provider" : "Provider"}
            <select
              value={config.provider}
              onChange={(e) => selectProvider(e.target.value as TomoAiProviderId)}
              aria-label={zh ? "服务商" : "Provider"}
              style={{ ...inputStyle, resize: "none", padding: "6px 8px" }}
            >
              {(Object.keys(TOMO_AI_PROVIDERS) as TomoAiProviderId[]).map((id) => (
                <option key={id} value={id}>
                  {zh ? TOMO_AI_PROVIDERS[id].labelZh : TOMO_AI_PROVIDERS[id].labelEn}
                </option>
              ))}
            </select>
          </label>
          <label style={fieldLabelStyle}>
            Base URL
            <input
              value={config.baseUrl}
              onChange={(e) => {
                invalidatePendingPlan();
                setConfig(changeTomoAiConfig(config,{baseUrl:e.target.value}));
              }}
              placeholder={providerMeta.defaultBaseUrl}
              spellCheck={false}
              style={{ ...inputStyle, padding: "6px 8px" }}
            />
          </label>
          <label style={fieldLabelStyle}>
            Model
            <input
              value={config.model}
              onChange={(e) => {
                invalidatePendingPlan();
                setConfig(changeTomoAiConfig(config,{model:e.target.value}));
              }}
              placeholder={providerMeta.defaultModel}
              spellCheck={false}
              style={{ ...inputStyle, padding: "6px 8px" }}
            />
          </label>
          <label style={fieldLabelStyle}>
            API Key
            <input
              type="password"
              value={config.apiKey}
              onChange={(e) => {
                invalidatePendingPlan();
                setConfig(changeTomoAiConfig(config,{apiKey:e.target.value}));
              }}
              placeholder={providerMeta.requiresKey ? "sk-…" : zh ? "无需密钥" : "not required"}
              autoComplete="off"
              style={{ ...inputStyle, padding: "6px 8px" }}
            />
          </label>
          <div style={{ fontSize: 10, lineHeight: 1.4, color: "#8fa6bc" }}>
            {providerMeta.requiresKey
              ? zh
                ? "密钥仅在本次会话使用。更换服务或地址后需重新输入。"
                : "Session key only. Re-enter after changing provider or address."
              : zh
                ? "该服务商无需 API 密钥（本地引擎 / Magpie 网关）。"
                : "No API key required for this provider (local engine / Magpie gateway)."}
          </div>
          <button type="button" onClick={persistConfig} style={{ ...planBtnStyle, justifyContent: "center" }}>
            <KeyRound size={12} />
            {zh ? "保存 Save" : "Save"}
          </button>
        </div>
      )}

      {!collapsed && (
        <div
          style={{
            display: "flex",
            flexDirection: "column",
            gap: 8,
            padding: 10,
            overflowY: "auto",
            maxHeight: "min(64vh, 560px)",
          }}
        >
          {/* Bilingual tabs: 技能 Skills / 生成 & 预览 Plan */}
          <div style={{ display: "flex", gap: 4, background: "#10161d", borderRadius: 9, padding: 3 }} role="tablist">
            <button type="button" role="tab" aria-selected={activeTab === "skills"} onClick={() => setActiveTab("skills")} style={tabStyle(activeTab === "skills")}>
              {zh ? "技能 Skills" : "Skills"}
            </button>
            <button type="button" role="tab" aria-selected={activeTab === "plan"} onClick={() => setActiveTab("plan")} style={tabStyle(activeTab === "plan")}>
              {zh ? "生成 & 预览 Plan" : "Plan & Preview"}
            </button>
          </div>

          {activeTab === "skills" ? (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <div style={sectionTitleStyle}>{zh ? "技能 Skills" : "Skills"}</div>
                <div style={{ flex: 1 }} />
                <button type="button" onClick={() => fileInputRef.current?.click()} style={smallBtnStyle}>
                  <Plus size={12} />
                  {zh ? "导入 SKILL.md" : "Import SKILL.md"}
                </button>
                <input
                  ref={fileInputRef}
                  type="file"
                  accept=".md,.txt"
                  onChange={(e) => void importSkillFile(e)}
                  style={{ display: "none" }}
                  aria-label={zh ? "导入自定义 SKILL.md" : "Import custom SKILL.md"}
                />
              </div>
              <div style={{ fontSize: 10.5, lineHeight: 1.4, color: "#8fa6bc" }}>
                {zh
                  ? "8 套建筑与科研技能 + 自定义 SKILL.md"
                  : "8 built-in architecture & research skills + custom SKILL.md"}
              </div>

              {/* Category filter pills: 全部 / 建筑 / 城市 / 科研分析 / 出图 */}
              <div style={{ display: "flex", flexWrap: "wrap", gap: 5 }} role="tablist" aria-label={zh ? "技能分类" : "Skill categories"}>
                {SKILL_FILTERS.map((filter) => {
                  const active = skillFilter === filter.id;
                  return (
                    <button
                      key={filter.id}
                      type="button"
                      role="tab"
                      aria-selected={active}
                      onClick={() => setSkillFilter(filter.id)}
                      style={{
                        padding: "4px 10px",
                        borderRadius: 999,
                        border: active ? "1px solid rgba(126,211,160,0.7)" : "1px solid rgba(255,255,255,0.16)",
                        background: active ? "#1f5c3a" : "#22303f",
                        color: active ? "#c9f5da" : "#bfe3ff",
                        fontSize: 11,
                        fontWeight: active ? 700 : 400,
                        cursor: "pointer",
                        fontFamily: "var(--sans)",
                      }}
                    >
                      {zh ? filter.zh : filter.en}
                    </button>
                  );
                })}
              </div>

              <div style={{ display: "flex", flexDirection: "column", gap: 4, maxHeight: 230, overflowY: "auto", paddingRight: 2 }}>
                {filteredSkills.map((skill) => {
                  const catLabel = SKILL_CATEGORY_LABELS[skill.category] ?? { zh: skill.category, en: skill.category };
                  const runnable = skill.commands.filter((l) => l.trim() && !l.trim().startsWith("#")).length;
                  const title = zh ? skill.titleZh || skill.name : skill.titleEn || skill.name;
                  const description = zh
                    ? skill.descriptionZh || skill.descriptionEn
                    : skill.descriptionEn || skill.descriptionZh;
                  return (
                    <div
                      key={skill.id}
                      role="button"
                      tabIndex={0}
                      onClick={() => applySkill(skill)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          applySkill(skill);
                        }
                      }}
                      title={description}
                      style={skillCardStyle}
                    >
                      <span style={categoryChipStyle}>{zh ? catLabel.zh : catLabel.en}</span>
                      <span style={{ flex: 1, minWidth: 0 }}>
                        <span style={{ display: "block", fontWeight: 600, whiteSpace: "nowrap", overflow: "hidden", textOverflow: "ellipsis" }}>
                          {title}
                        </span>
                        <span
                          style={{
                            display: "block",
                            fontSize: 10.5,
                            color: "#8fa6bc",
                            whiteSpace: "nowrap",
                            overflow: "hidden",
                            textOverflow: "ellipsis",
                          }}
                        >
                          {description}
                        </span>
                      </span>
                      <span style={{ flex: "none", fontSize: 10, color: "#8fa6bc" }}>{runnable} cmd</span>
                      {skill.source === "imported" && (
                        <button
                          type="button"
                          title={zh ? "删除导入技能" : "Delete imported skill"}
                          aria-label={zh ? `删除技能 ${title}` : `Delete skill ${title}`}
                          onClick={(e) => {
                            e.stopPropagation();
                            removeCustomSkill(skill.id);
                          }}
                          style={iconBtnStyle}
                        >
                          <Trash2 size={12} />
                        </button>
                      )}
                    </div>
                  );
                })}
              </div>
            </div>
          ) : (
            <div style={{ display: "flex", flexDirection: "column", gap: 6 }}>
              {bounds && <ReviewReading lines={reviewLines(bounds, zh)} sources={reviewSources(elevationMeshes ?? [], zh)} zh={zh} />}
              {courtyard ? (
                <ReviewReading lines={reviewLines(courtyard.metrics, zh)} sources={reviewSources(courtyard.sources, zh, true)} zh={zh} />
              ) : hint ? (
                <div style={{ fontSize: 12, color: "#bfe3ff" }}>{hint}</div>
              ) : selectedOutline ? (
                <div style={{ fontSize: 12, color: "#bfe3ff" }}>
                  {outline ? (
                    <>
                      <ReviewReading lines={reviewLines(outline, zh)} sources={reviewSources([selectedOutline], zh)} zh={zh} />
                      <div>{zh ? "可加选一个同标高内圈试算，内圈不能碰边或穿越凹口。"
                        : "Add one ring at the same Z strictly inside the outline to test a deduction."}</div>
                    </>
                  ) : <>
                    <div style={sectionTitleStyle}>{zh ? "轮廓核查 · 本地只读" : "Outline · Local read-only"}</div>
                    {zh ? "请选择一条水平闭合且不自交的折线（最多 512 个点）。"
                      : "Select a simple closed horizontal polyline (up to 512 points)."}
                  </>}
                </div>
              ) : bounds || exactOnlyPilot ? null : <>
              <div style={sectionTitleStyle}>{zh ? "调整图块标高 · 本地" : "Block elevation · Local"}</div>
              {eligibleBlock !== null && selectedCount > 0 ? (
                <div style={{ display: "flex", alignItems: "center", gap: 5, fontSize: 12 }}>
                  <span title={eligibleBlock} style={{ flex: 1, overflow: "hidden", whiteSpace: "nowrap", textOverflow: "ellipsis" }}>{eligibleBlock}</span>
                  <label>ΔZ <input
                    style={{ ...inputStyle, width: 72 }}
                    value={rise}
                    aria-label={zh ? "相对标高变化（毫米）" : "Elevation change (mm)"}
                    onChange={e => { clearPlan(); setPrompt(""); setRise(e.target.value); }}
                  /> mm</label>
                  <button type="button" style={planBtnStyle}
                    disabled={!/^[+-]?\d+(?:\.\d+)?$/.test(rise.trim()) || !Number.isFinite(Number(rise)) || !Number(rise)}
                    onClick={() => previewMove(elevationPrompt(rise.trim()))}>
                    {zh ? "预览标高" : "Preview Z"}
                  </button>
                </div>
              ) : (
                <div style={{ fontSize: 12, color: "#bfe3ff" }}>
                  {zh ? "在视口完整选中一个可编辑的网格图块，即可预览抬高或降低后的插入点。"
                    : "Select all members of one editable mesh block to preview its new insertion point."}
                </div>
              )}
              </>}

              <div style={{ display: "flex", flexWrap: "wrap", alignItems: "center", gap: 5 }}>
                <span style={{ fontSize: 11.5, opacity: 0.8 }}>
                  {zh ? `已选择 ${selectedCount} 个对象` : `${selectedCount} selected`}
                </span>
                <button
                  type="button"
                  onClick={() => prepareLocalScript([selectedCount > 0 ? "ZoomSelected" : "ZoomExtents"])}
                  style={chipStyle}
                >
                  {selectedCount > 0
                    ? zh ? "缩放到选择" : "Zoom to selection"
                    : zh ? "缩放到全部" : "Zoom extents"}
                </button>
                {selectedCount > 0 && (
                  <button type="button" onClick={() => prepareLocalScript(["Isolate"])} style={chipStyle}>
                    {zh ? "隔离选择" : "Isolate selection"}
                  </button>
                )}
                <button type="button" onClick={() => prepareLocalScript(["Unisolate"])} style={chipStyle}>
                  {zh ? "取消隔离" : "Unisolate"}
                </button>
              </div>

              <div style={{ fontSize: 11.5, color: "#9fc4e8" }}>
                {hasDesktopPlan
                  ? (zh ? "TOMOAI 只读规划仅在本机分析文字。生成 Plan 使用上方选定的服务。"
                    : "TOMOAI reviews text locally. Generate Plan uses the selected provider.")
                  : config.provider !== "local" ? (zh ? "在线规划不附带场景。图块标高请用上方本地预览。" : "Online planning excludes the scene. Use the local elevation preview above.") : zh ? "本地规划按关键词匹配模板。先核对命令，再应用到场景。"
                  : "Local planning matches templates by keyword. Review commands before applying."}
              </div>
              <textarea
                value={prompt}
                onChange={(e) => {
                  clearPlan();
                  setPrompt(e.target.value);
                }}
                onKeyDown={(e) => {
                  if (e.nativeEvent.isComposing || e.keyCode === 229) return;
                  if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                    e.preventDefault();
                    void generatePlan();
                  }
                }}
                rows={3}
                placeholder={
                  !eligibleBlock
                    ? selectedCount===1
                      ? (zh ? "例如：将选中对象沿 Z 轴移动 450 mm" : "Example: Move the selected object by 450 mm along Z")
                      : (zh ? "例如：缩放到全部" : "Example: Zoom extents")
                    : zh
                    ? "例如：将选中图块沿 X 轴移动 2 米"
                    : "Example: Move the selected block by 2 m along X"
                }
                aria-label={zh ? "自然语言规划描述" : "Natural-language plan prompt"}
                style={inputStyle}
              />

              <div style={{ display: "flex", alignItems: "center", gap: 6 }}>
                <button
                  type="button"
                  onClick={() => void generatePlan()}
                  disabled={loadingPlan || !canGeneratePlan}
                  style={{
                    ...planBtnStyle,
                    opacity: loadingPlan ? 0.72 : !canGeneratePlan ? 0.55 : 1,
                    cursor: loadingPlan ? "wait" : !canGeneratePlan ? "not-allowed" : "pointer",
                  }}
                >
                  {loadingPlan ? <Loader2 size={13} className="tomo-spin" /> : <Wand2 size={13} />}
                  {loadingPlan ? (zh ? "规划中…" : "Planning…") : zh ? "规划生成 Plan" : "Generate Plan"}
                </button>
                {hasDesktopPlan && (
                  <button type="button" style={secondaryBtnStyle}
                    disabled={loadingPlan || !canGeneratePlan || !!reviewedCreation || !!move || !!drawing || !!sheetPreview}
                    onClick={reviewLocalPlan}>
                    {zh ? "TOMOAI 只读规划" : "TOMOAI read-only plan"}
                  </button>
                )}
                {planSummary && (
                  <span
                    style={{
                      flex: 1,
                      minWidth: 0,
                      fontSize: 10.5,
                      color: "#9fc4e8",
                      whiteSpace: "nowrap",
                      overflow: "hidden",
                      textOverflow: "ellipsis",
                    }}
                    title={planSummary}
                  >
                    {planSummary}
                  </span>
                )}
              </div>

              {planNotes.length > 0 && (
                <div
                  style={{
                    display: "flex",
                    flexDirection: "column",
                    gap: 2,
                    fontSize: 10.5,
                    lineHeight: 1.4,
                    color: "#d8c48a",
                    background: "rgba(216,196,138,0.08)",
                    border: "1px solid rgba(216,196,138,0.25)",
                    borderRadius: 7,
                    padding: "5px 8px",
                  }}
                >
                  {planNotes.map((note, i) => (
                    <span key={i}>· {note}</span>
                  ))}
                </div>
              )}

              {sheetPreview && <TomoAIDrawingSheetPreview zh={zh} lease={sheetPreview}
                onAcknowledge={()=>{
                  if(sheetPreview!=="loading") sheetPreview.acknowledge();
                  refreshSheetPreview(value=>value+1);
                }}
                onDismiss={clearPlan}/>}
              {drawing && (
                <div role="group" aria-label={zh ? "本地图纸证据" : "Local drawing evidence"}
                  style={{display:"grid",gap:6,fontSize:12}}>
                  {drawing.kind==="blocked" ? <div>
                    {drawing.reason==="selection" ? (zh
                      ? "请选择一条明确的闭合 DXF 轮廓，不要混选。未建模。"
                      : "Select just one closed DXF contour. No model created.")
                      : drawing.reason==="units" ? (zh
                        ? "原图单位未核实。请确认图上一段已知长度及其单位。人工导入比例不作为建模证据。未建模。"
                        : "Drawing units are not verified. Confirm a known length and its units. A manual import scale is not modeling evidence. No model created.")
                      : drawing.reason==="source" ? (zh
                        ? "无法核实这条轮廓的来源、单位或原点。请普通导入 DXF 后重新选择。未建模。"
                        : "Cannot verify the contour source, units or origin. Import a DXF normally and reselect it. No model created.")
                        : (zh ? "无法验证轮廓或闭合挤出候选。未建模。" : "Could not verify the contour or a closed extrusion. No model created.")}
                    {!!drawing.loopCount && <div>{zh
                      ? `找到 ${drawing.loopCount} 个线段闭环候选。请选中目标的一条边或它的全部边；不会自动挑选。`
                      : `${drawing.loopCount} closed line candidates. Select one edge or the complete boundary of the intended candidate. No automatic choice.`}</div>}
                  </div> : <>
                    <div>{drawing.evidence.file} · {zh ? "图层" : "layer"} {drawing.evidence.layer}</div>
                    {drawing.evidence.lineRecords ? (
                      <details>
                        <summary>{zh ? "线段闭环来源" : "Line boundary sources"} ({drawing.evidence.lineRecords.length})</summary>
                        {drawing.evidence.lineRecords.map(record=><div key={record.entityId}>
                          {zh ? "解析记录" : "parsed record"} #{record.sourceRecord} · {record.entityId}
                        </div>)}
                      </details>
                    ) : <div>{drawing.evidence.file} · {zh ? "解析记录" : "parsed record"} #{drawing.evidence.sourceRecord}
                      {" · "}{drawing.evidence.entityId} · {drawing.evidence.layer}</div>}
                    <div>{drawing.evidence.metreScale} m/{zh ? "源单位" : "source unit"}
                      {" · "}{zh ? "DXF 声明" : "DXF declaration"} ({drawing.evidence.declaredUnit})</div>
                    <div>{zh ? "导入时减去的偏移" : "Offset subtracted at import"}: ({drawing.evidence.originOffsetMetres.join(", ")}) m</div>
                    {drawing.kind==="read-only" ? <div>{zh
                      ? "图纸证据只读。精确 AI 试点暂不支持从此候选建模。未创建模型。"
                      : "Drawing evidence is read-only. The exact AI pilot cannot model from this candidate. No model was created."}</div> : <>
                    <div>{zh ? "只创建无建筑分类的闭合挤出体。高度必须由你输入，不从图纸推断。"
                      : "Creates only a neutral closed extrusion. Enter the height yourself; no height is inferred from the drawing."}</div>
                    <label>{zh ? "挤出高度（必填单位）" : "Extrusion height (unit required)"} <input
                      value={drawingHeight}
                      aria-label={zh ? "挤出高度（必填单位）" : "Extrusion height (unit required)"}
                      placeholder="3000 mm" style={inputStyle}
                      onChange={e=>{
                        if(drawing.kind==="ready"){drawing.cancel();setDrawing({kind:"height",evidence:drawing.evidence});}
                        setDrawingHeight(e.target.value);
                      }}
                    /></label>
                    <button type="button" style={planBtnStyle} disabled={!drawingHeight.trim()} onClick={()=>{
                      if (isCurrentProject?.() === false || handleLockedProjectIntent()) return;
                      if(drawing.kind==="ready") drawing.cancel();
                      if(prepareDrawing) setDrawing(prepareDrawing(drawingHeight));
                    }}>{zh ? "校验并预览挤出" : "Validate and preview extrusion"}</button>
                    {drawing.kind==="height" && <div>{zh ? "请输入正高度，必须带 mm、cm 或 m。"
                      : "Enter a positive height in mm, cm or m."}</div>}
                    {drawing.kind==="ready" && <>
                      <div>{zh ? "数值预览（尚未写入，不显示视口网格）" : "Numeric preview (not committed or drawn in the viewport)"}</div>
                      <div>{zh ? "用户输入" : "Operator input"}: {drawing.heightInput} = {drawing.heightMetres} m ·
                        {" "}{Number(drawing.area.toPrecision(8))} m² · {Number(drawing.volume.toPrecision(8))} m³</div>
                      <div>{zh ? "底面 Z（保留原轮廓）" : "Base Z (retained from source contour)"}: {drawing.baseZ} m</div>
                      <button type="button" style={runBtnStyle} onClick={()=>{
                        if (isCurrentProject?.() === false || handleLockedProjectIntent()) return;
                        try {
                          const ok=drawing.confirm();
                          setStatus(ok ? (zh ? "已创建一个可编辑挤出体，原轮廓保留。" : "Created one editable extrusion. Source contour retained.")
                            : (zh ? "候选已失效或工程拒绝提交；请重新预览。" : "Candidate is stale or was rejected. Preview again."));
                        } catch {
                          setStatus(zh ? "无法确认是否完成，请核对工程。" : "Could not verify publication. Check the document.");
                        } finally {setDrawing(null);}
                      }}>{zh ? "确认创建挤出体" : "Confirm extrusion"}</button>
                    </>}
                    </>}
                  </>}
                  <button type="button" style={secondaryBtnStyle} onClick={clearPlan}>
                    {zh ? "取消" : "Cancel"}
                  </button>
                </div>
              )}

              {move && (
                <div role="group" aria-label={zh ? "确认移动" : "Confirm move"}>
                  <div style={{ fontSize: 12, lineHeight: 1.6, overflowWrap: "anywhere" }}>
                    <strong>{move.name}</strong> · {move.kind==="mesh"
                      ? (zh ? "包围盒中心预览，尚未应用" : "Bounding-box centre preview, not applied")
                      : (zh ? "插入点预览，尚未应用" : "Insertion point preview, not applied")}
                    <div>{move.preview}</div>
                  </div>
                  <button type="button" style={runBtnStyle} onClick={()=>{
                    if (isCurrentProject?.() === false || handleLockedProjectIntent()) return;
                    try {
                      const ok=move.confirm();
                      setStatus(ok ? (move.kind==="mesh"
                        ? (zh ? "已移动所选对象。" : "Moved selected object.")
                        : (zh ? "已移动所选实例。" : "Moved selected instance.")) :
                        (zh ? "移动未提交，请核对选集后重新预览。" : "Move not committed. Check the selection and preview again."));
                    } catch {
                      setStatus(zh ? "无法确认移动是否完成，请检查工程。" : "Could not verify the move. Check the document.");
                    } finally {
                      setMove(null);
                    }
                  }}>{zh ? "确认移动" : "Confirm Move"}</button>
                  <button type="button" style={secondaryBtnStyle} onClick={()=>{move.cancel();setMove(null);}}>
                    {zh ? "取消" : "Cancel"}
                  </button>
                </div>
              )}
              {!move && !drawing && !sheetPreview && <>
              {scriptDraft.source==="proposal" && script.length>0 && !reviewedCreation &&
                <p role="status">{zh ? "此 AI 方案只供查看，未注册精确内核操作，不能直接执行。"
                  : "Read-only AI proposal. These operations are not registered for exact model writes."}</p>}
              <textarea
                value={script.join("\n")}
                readOnly={scriptDraft.source==="proposal"}
                onChange={(e) => {
                  if(scriptDraft.source==="proposal") return;
                  clearPlan();
                  setScript(e.target.value.split("\n"));
                }}
                rows={script.length ? 6 : 2}
                spellCheck={false}
                aria-label={scriptDraft.source==="proposal" && !reviewedCreation
                  ? (zh ? "AI 建模方案（只读）" : "AI model proposal (read-only)")
                  : (zh ? "命令脚本（可编辑）" : "Command script (editable)")}
                style={{ ...inputStyle, fontFamily: "var(--mono, ui-monospace, Consolas, monospace)", fontSize: 11.5, lineHeight: 1.5 }}
              />

              <div style={{ display: "flex", gap: 6 }}>
                <button
                  type="button"
                  onClick={runScript}
                  disabled={!hasRunnableScript}
                  style={{ ...runBtnStyle, opacity: hasRunnableScript ? 1 : 0.55, cursor: hasRunnableScript ? "pointer" : "not-allowed" }}
                >
                  <Play size={13} />
                  {zh ? "应用到场景 Run" : "Run"}
                </button>
                <button type="button" onClick={undo} style={secondaryBtnStyle}>
                  <Undo2 size={13} />
                  {zh ? "撤销 Undo" : "Undo"}
                </button>
                {scriptDraft.source==="proposal" && script.length>0 && !reviewedCreation &&
                  <button type="button" onClick={clearPlan} style={secondaryBtnStyle}>
                    {zh ? "新建手动脚本" : "New manual script"}
                  </button>}
                <button type="button" onClick={clearPlan} style={clearBtnStyle}>
                  {zh ? "清空" : "Clear"}
                </button>
              </div>
              </>}
            </div>
          )}

          <div style={{ fontSize: 11, lineHeight: 1.45, color: "#8fa6bc" }}>
            {move || sheetPreview ? null : status ??
              (zh
                ? "TOMO AI · 图谋智能 — 本地引擎零密钥可用；BYOK 支持 DeepSeek / OpenAI / Gemini / Anthropic / Magpie。"
                : "TOMO AI · Design Copilot — the local engine needs no key; BYOK supports DeepSeek / OpenAI / Gemini / Anthropic / Magpie.")}
          </div>
        </div>
      )}
    </div>
  );
}
export default TomoAIPanel;

function ReviewReading({ lines, sources, zh }: { lines: string[]; sources: string[]; zh: boolean }) {
  const [heading, value, ...details] = lines;
  const text = [...lines, ...sources].join("\n");
  return (
    <div style={{ fontSize: 12, color: "#bfe3ff", userSelect: "text" }}>
      <div style={sectionTitleStyle}>{heading}</div>
      <strong>{value}</strong>
      {details.map(line => <div key={line}>{line}</div>)}
      <div style={{ overflowWrap: "anywhere", maxHeight: 84, overflowY: "auto" }}>
        {sources.map(line => <div key={line}>{line}</div>)}
      </div>
      <CopyReading key={text} text={text} zh={zh} />
    </div>
  );
}

function CopyReading({ text, zh }: { text: string; zh: boolean }) {
  const [status, setStatus] = useState<"idle" | "busy" | "done" | "error">("idle");
  async function copy() {
    setStatus("busy");
    try {
      await navigator.clipboard.writeText(text);
      setStatus("done");
    } catch {
      setStatus("error");
    }
  }
  return (
    <div>
      <button type="button" style={smallBtnStyle} disabled={status === "busy"} onClick={copy}>
        {zh ? "复制测量结果" : "Copy measurement"}
      </button>
      <span role="status">{status === "done" ? (zh ? " 已复制" : " Copied")
        : status === "error" ? (zh ? " 复制失败，请手动复制下方文字。" : " Copy failed. Copy the text below manually.") : ""}</span>
      {status === "error" && <textarea readOnly rows={5} style={{ width: "100%" }}
        aria-label={zh ? "测量结果" : "Measurement"} value={text} onFocus={e => e.currentTarget.select()} />}
    </div>
  );
}
