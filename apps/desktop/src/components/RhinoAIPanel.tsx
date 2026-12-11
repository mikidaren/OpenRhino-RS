import { useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { ChevronDown, ChevronUp, Play, Sparkles, Wand2, X } from "lucide-react";
import type { AppLanguage } from "../i18n/index";

/* ------------------------------------------------------------------ */
/* Wave R9-1B: Rhino 9 `RhinoAI` natural-language CAD assistant.       */
/* Deterministic, on-device rule-based generator — no external APIs,  */
/* no API keys. The generated OpenRhino command script is editable in */
/* the panel and executed line-by-line on the live scene via the      */
/* normal command pipeline (`onRunCommand`).                          */
/* ------------------------------------------------------------------ */

export interface RhinoAIPromptSignal {
  seq: number;
  prompt: string;
}

export interface RhinoAIPanelProps {
  open: boolean;
  onOpen: () => void;
  onClose: () => void;
  onRunCommand: (cmd: string) => void;
  language?: AppLanguage;
  /** `RhinoAI Prompt="…"` from the command line lands here (seq-gated). */
  promptSignal?: RhinoAIPromptSignal | null;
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
 * an editable OpenRhino command script (one command per line) out.
 * Pure function — same prompt always yields the same script.
 */
export function generateRhinoAIScript(prompt: string): string[] {
  const text = (prompt ?? "").trim().toLowerCase();
  if (!text) {
    return [
      "# RhinoAI: describe a building, pavilion or bridge above, then press Generate. #",
      box(12, 8, 6, 0, 0, 3),
    ];
  }
  const lines: string[] = [`# RhinoAI: ${prompt.trim()}`];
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

/* ------------------------------------------------------------------ */
/* Q-14B: 12 Rhino 9 architectural templates (3 per category).         */
/* One click populates the prompt + editable script and runs it.      */
/* ------------------------------------------------------------------ */

export const RHINO_AI_TEMPLATE_CATEGORIES = [
  "Architecture",
  "SubD",
  "Drafting",
  "Analysis",
] as const;

export type RhinoAITemplateCategory = (typeof RHINO_AI_TEMPLATE_CATEGORIES)[number];

export interface RhinoAITemplate {
  id: string;
  title: string;
  category: RhinoAITemplateCategory;
  prompt: string;
  script: string[];
}

export const RHINO_AI_TEMPLATES: RhinoAITemplate[] = [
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

const EXAMPLES: { en: string; zh: string }[] = [
  { en: "12m twisted glass pavilion", zh: "12m 扭转玻璃亭" },
  { en: "3-story slab building", zh: "3 层板楼建筑" },
  { en: "parametric arch bridge", zh: "参数化拱桥" },
  { en: "glass dome", zh: "玻璃穹顶" },
];

const panelStyle: CSSProperties = {
  position: "fixed",
  right: 14,
  bottom: 64,
  width: 340,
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

export function RhinoAIPanel({
  open,
  onOpen,
  onClose,
  onRunCommand,
  language = "en",
  promptSignal = null,
}: RhinoAIPanelProps): JSX.Element {
  const zh = language === "zh-CN";
  const [prompt, setPrompt] = useState("");
  const [script, setScript] = useState<string[]>(() => generateRhinoAIScript("12m twisted glass pavilion"));
  const [collapsed, setCollapsed] = useState(false);
  const [templateCategory, setTemplateCategory] = useState<
    RhinoAITemplateCategory | "All"
  >("All");
  const [status, setStatus] = useState<string | null>(null);
  const lastSignalSeqRef = useRef<number | null>(null);

  /* `RhinoAI Prompt="…"` (command line / aliases AI, OpenRhinoAI). */
  useEffect(() => {
    if (!promptSignal || promptSignal.seq === lastSignalSeqRef.current) return;
    lastSignalSeqRef.current = promptSignal.seq;
    if (promptSignal.prompt.trim()) {
      setPrompt(promptSignal.prompt);
      setScript(generateRhinoAIScript(promptSignal.prompt));
      setStatus(zh ? "已按指令生成脚本 — 点击 Run 执行。" : "Script generated from command — press Run to execute.");
    }
  }, [promptSignal, zh]);

  const generate = (text: string) => {
    const next = generateRhinoAIScript(text);
    setScript(next);
    const runnable = next.filter((l) => l.trim() && !l.trim().startsWith("#")).length;
    setStatus(
      zh
        ? `已生成 ${runnable} 条命令（可编辑）— 点击 Run 在当前场景执行。`
        : `Generated ${runnable} command(s) — edit freely, then Run on the live scene.`,
    );
  };

  /** Q-14B: 1-click template — populate prompt + script and run instantly. */
  const applyTemplate = (template: RhinoAITemplate) => {
    setPrompt(template.prompt);
    setScript(template.script);
    const runnable = template.script
      .map((l) => l.trim())
      .filter((l) => l && !l.startsWith("#"));
    for (const line of runnable) onRunCommand(line);
    setStatus(
      zh
        ? `已应用模板「${template.title}」并执行 ${runnable.length} 条命令。`
        : `Applied template “${template.title}” and ran ${runnable.length} command(s).`,
    );
  };

  const runScript = () => {
    const runnable = script.map((l) => l.trim()).filter((l) => l && !l.startsWith("#"));
    if (runnable.length === 0) {
      setStatus(zh ? "脚本为空 — 先描述或粘贴命令。" : "Script is empty — describe a form or paste commands first.");
      return;
    }
    for (const line of runnable) onRunCommand(line);
    setStatus(zh ? `已执行 ${runnable.length} 条命令。` : `Executed ${runnable.length} command(s) on the live scene.`);
  };

  if (!open) {
    return (
      <button
        type="button"
        onClick={onOpen}
        title={zh ? "打开 RhinoAI 助手 (RhinoAI)" : "Open the RhinoAI assistant (RhinoAI)"}
        style={{
          position: "fixed",
          right: 14,
          bottom: 64,
          zIndex: 80,
          display: "inline-flex",
          alignItems: "center",
          gap: 7,
          padding: "8px 13px",
          borderRadius: 999,
          border: "1px solid rgba(120,190,255,0.45)",
          background: "linear-gradient(180deg, #2b4a68, #1b324b)",
          color: "#cfe9ff",
          fontSize: 12.5,
          fontWeight: 700,
          cursor: "pointer",
          boxShadow: "0 12px 30px rgba(0,0,0,0.45)",
          fontFamily: "var(--sans)",
        }}
      >
        <Sparkles size={15} />
        RhinoAI
      </button>
    );
  }

  return (
    <div style={panelStyle} role="dialog" aria-label={zh ? "RhinoAI 助手" : "RhinoAI assistant"}>
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 7,
          padding: "8px 10px",
          background: "linear-gradient(180deg, #2f4b66, #1d2f44)",
          borderBottom: "1px solid rgba(0,0,0,0.5)",
        }}
      >
        <Sparkles size={15} style={{ color: "#8fd0ff", flex: "none" }} />
        <span style={{ flex: 1, fontSize: 13, fontWeight: 700, letterSpacing: "0.02em" }}>
          RhinoAI
          <span style={{ fontWeight: 500, fontSize: 11, color: "#9fc4e8" }}>
            {" "}
            · {zh ? "自然语言建模" : "natural-language CAD"}
          </span>
        </span>
        <button
          type="button"
          aria-label={collapsed ? (zh ? "展开" : "Expand") : zh ? "折叠" : "Collapse"}
          title={collapsed ? (zh ? "展开" : "Expand") : zh ? "折叠" : "Collapse"}
          onClick={() => setCollapsed((v) => !v)}
          style={headerBtnStyle}
        >
          {collapsed ? <ChevronDown size={15} /> : <ChevronUp size={15} />}
        </button>
        <button type="button" aria-label={zh ? "关闭" : "Close"} title={zh ? "关闭" : "Close"} onClick={onClose} style={headerBtnStyle}>
          <X size={15} />
        </button>
      </div>

      {!collapsed && (
        <div style={{ display: "flex", flexDirection: "column", gap: 8, padding: 10 }}>
          <div style={{ display: "flex", flexWrap: "wrap", gap: 5 }}>
            {EXAMPLES.map((ex) => (
              <button
                key={ex.en}
                type="button"
                onClick={() => {
                  setPrompt(ex.en);
                  generate(ex.en);
                }}
                style={{
                  padding: "4px 9px",
                  borderRadius: 999,
                  border: "1px solid rgba(255,255,255,0.16)",
                  background: "#22303f",
                  color: "#bfe3ff",
                  fontSize: 11,
                  cursor: "pointer",
                  fontFamily: "var(--sans)",
                }}
              >
                {zh ? ex.zh : ex.en}
              </button>
            ))}
          </div>

          {/* Q-14B: architectural template gallery with category filter pills */}
          <div style={{ display: "flex", flexDirection: "column", gap: 5 }}>
            <div
              style={{
                fontSize: 11,
                fontWeight: 700,
                letterSpacing: "0.04em",
                color: "#9fc4e8",
                textTransform: "uppercase",
              }}
            >
              {zh ? "Rhino 9 模板 · 点击即填充并运行" : "Rhino 9 Templates · 1-click populate & run"}
            </div>
            <div style={{ display: "flex", flexWrap: "wrap", gap: 5 }} role="tablist" aria-label={zh ? "模板分类" : "Template categories"}>
              {(["All", ...RHINO_AI_TEMPLATE_CATEGORIES] as const).map((cat) => {
                const active = templateCategory === cat;
                return (
                  <button
                    key={cat}
                    type="button"
                    role="tab"
                    aria-selected={active}
                    onClick={() => setTemplateCategory(cat)}
                    style={{
                      padding: "4px 10px",
                      borderRadius: 999,
                      border: active
                        ? "1px solid rgba(126,211,160,0.7)"
                        : "1px solid rgba(255,255,255,0.16)",
                      background: active ? "#1f5c3a" : "#22303f",
                      color: active ? "#c9f5da" : "#bfe3ff",
                      fontSize: 11,
                      fontWeight: active ? 700 : 400,
                      cursor: "pointer",
                      fontFamily: "var(--sans)",
                    }}
                  >
                    {cat === "All" ? (zh ? "全部" : "All") : cat}
                  </button>
                );
              })}
            </div>
            <div
              style={{
                display: "flex",
                flexDirection: "column",
                gap: 4,
                maxHeight: 168,
                overflowY: "auto",
                paddingRight: 2,
              }}
            >
              {RHINO_AI_TEMPLATES.filter(
                (tpl) => templateCategory === "All" || tpl.category === templateCategory,
              ).map((tpl) => {
                const runnable = tpl.script.filter(
                  (l) => l.trim() && !l.trim().startsWith("#"),
                ).length;
                return (
                  <button
                    key={tpl.id}
                    type="button"
                    onClick={() => applyTemplate(tpl)}
                    title={tpl.prompt}
                    style={{
                      display: "flex",
                      alignItems: "center",
                      gap: 7,
                      textAlign: "left",
                      padding: "6px 9px",
                      borderRadius: 8,
                      border: "1px solid rgba(255,255,255,0.13)",
                      background: "#1b2836",
                      color: "#dbeafe",
                      fontSize: 12,
                      cursor: "pointer",
                      fontFamily: "var(--sans)",
                    }}
                  >
                    <span
                      style={{
                        flex: "none",
                        padding: "1px 7px",
                        borderRadius: 999,
                        background: "#27384c",
                        color: "#8fd0ff",
                        fontSize: 10,
                        fontWeight: 700,
                      }}
                    >
                      {tpl.category}
                    </span>
                    <span style={{ flex: 1, minWidth: 0 }}>{tpl.title}</span>
                    <span style={{ flex: "none", fontSize: 10.5, color: "#8fa6bc" }}>
                      {runnable} cmd
                    </span>
                    <Play size={12} style={{ flex: "none", color: "#7ed3a0" }} />
                  </button>
                );
              })}
            </div>
          </div>

          <textarea
            value={prompt}
            onChange={(e) => setPrompt(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && (e.metaKey || e.ctrlKey)) {
                e.preventDefault();
                generate(prompt);
                runScript();
              }
            }}
            rows={2}
            placeholder={
              zh
                ? "例如：12m 扭转玻璃亭、3 层板楼、参数化拱桥…"
                : 'e.g. "12m twisted glass pavilion", "3-story slab building", "parametric arch bridge"'
            }
            aria-label={zh ? "CAD 描述" : "CAD prompt"}
            style={inputStyle}
          />

          <div style={{ display: "flex", gap: 6 }}>
            <button
              type="button"
              onClick={() => generate(prompt)}
              style={{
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
              }}
            >
              <Wand2 size={13} />
              {zh ? "生成脚本" : "Generate"}
            </button>
            <button
              type="button"
              onClick={runScript}
              style={{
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
              }}
            >
              <Play size={13} />
              Run
            </button>
            <button
              type="button"
              onClick={() => {
                setScript([]);
                setStatus(null);
              }}
              style={{
                padding: "6px 10px",
                borderRadius: 7,
                border: "1px solid transparent",
                background: "transparent",
                color: "#9fb0c3",
                fontSize: 12,
                cursor: "pointer",
                fontFamily: "var(--sans)",
              }}
            >
              {zh ? "清空" : "Clear"}
            </button>
          </div>

          <textarea
            value={script.join("\n")}
            onChange={(e) => setScript(e.target.value.split("\n"))}
            rows={9}
            spellCheck={false}
            aria-label={zh ? "命令脚本（可编辑）" : "Command script (editable)"}
            style={{ ...inputStyle, fontFamily: "var(--mono, ui-monospace, Consolas, monospace)", fontSize: 11.5, lineHeight: 1.5 }}
          />

          <div style={{ fontSize: 11, lineHeight: 1.45, color: "#8fa6bc" }}>
            {status ??
              (zh
                ? "本地规则生成器 — 无需 API 密钥。Run 将逐行在当前场景执行。"
                : "On-device rule-based generator — no API key required. Run executes each line on the live scene.")}
          </div>
        </div>
      )}
    </div>
  );
}

export default RhinoAIPanel;
