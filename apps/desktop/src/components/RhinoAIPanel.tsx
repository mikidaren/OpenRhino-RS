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
