// Authentic Rhino 8/9 "Options" dialog for TOMO3D.
//
// Left tree navigation (Document Properties / Rhino Options) + right live
// settings pane. Every control edits the controlled `options` state through
// `onChange` immediately (sun sliders move the sun live, grid edits re-grid
// the viewport), `OK` persists via `saveRhinoOptions`, and Reset / Import /
// Export handle the full defaults JSON round-trip.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import {
  Building2,
  Check,
  ChevronDown,
  ChevronRight,
  Clock,
  Compass,
  Download,
  Keyboard,
  Layers,
  LayoutGrid,
  Monitor,
  Palette,
  RotateCcw,
  Ruler,
  Sun,
  Terminal,
  Upload,
  X,
} from "lucide-react";
import {
  BIM_MODE_EVENT,
  DEFAULT_ARCH_LEVELS,
  DEFAULT_RHINO_OPTIONS,
  loadBimMode,
  saveBimMode,
  saveRhinoOptions,
} from "../rhino/arch";
import { setViewportInteractionProfile, useViewportInteractionProfile } from "../rhino/interactionPreference";
import { setWallCutEnabled, useWallCutPreference } from "../rhino/wallCutPreference";
import { setSuperLineFaceSplitEnabled, useSuperLineFaceSplitPreference } from "../rhino/superLineFaceSplitPreference";
import { formatRhinoAliasText, parseRhinoAliasText } from "../rhino/options";
import type { RhinoOptionsState, RhinoUnitSystem } from "../types/blueprint";
import { t } from "../i18n/index";
import type { AppLanguage } from "../i18n/index";
import {
  QUALITY_PRESETS,
  loadGraphicsQuality,
  saveGraphicsQuality,
} from "../viewport/graphicsQuality";
import type { GraphicsQualityPreset, GraphicsQualitySettings } from "../viewport/graphicsQuality";

/** Fired on `window` whenever graphics quality changes so Viewport3D / App re-apply it live. */
export const GRAPHICS_QUALITY_EVENT = "tomo:graphics-quality-changed";

export interface RhinoOptionsModalProps {
  open: boolean;
  initialSection?: string;
  options: RhinoOptionsState;
  onChange: (next: RhinoOptionsState) => void;
  onResetDefaults: () => void;
  onClose: () => void;
}

type SectionId =
  | "units"
  | "grid"
  | "render"
  | "levels"
  | "appearance"
  | "display"
  | "modeling"
  | "aliases"
  | "keyboard";

interface SectionDef {
  id: SectionId;
  label: string;
}

const TREE: { group: string; groupKey: string; items: (SectionDef & { labelKey: string })[] }[] = [
  {
    group: "Document Properties",
    groupKey: "options.group.document",
    items: [
      { id: "units", label: "Units", labelKey: "options.section.units" },
      { id: "grid", label: "Grid", labelKey: "options.section.grid" },
      { id: "render", label: "Render & Sun", labelKey: "options.section.render" },
      { id: "levels", label: "Levels (BIM)", labelKey: "options.section.levels" },
    ],
  },
  {
    group: "Rhino Options",
    groupKey: "options.group.rhino",
    items: [
      { id: "appearance", label: "Appearance", labelKey: "options.section.appearance" },
      { id: "display", label: "Display Modes", labelKey: "options.section.display" },
      { id: "modeling", label: "Modeling Aids", labelKey: "options.section.modeling" },
      { id: "aliases", label: "Aliases", labelKey: "options.section.aliases" },
      { id: "keyboard", label: "Keyboard", labelKey: "options.section.keyboard" },
    ],
  },
];

const SECTION_ICONS: Record<SectionId, ReactNode> = {
  units: <Ruler size={14} />,
  grid: <LayoutGrid size={14} />,
  render: <Sun size={14} />,
  levels: <Layers size={14} />,
  appearance: <Palette size={14} />,
  display: <Monitor size={14} />,
  modeling: <Compass size={14} />,
  aliases: <Terminal size={14} />,
  keyboard: <Keyboard size={14} />,
};

const SECTION_ALIASES: Record<string, SectionId> = {
  unit: "units",
  units: "units",
  documentunits: "units",
  grid: "grid",
  render: "render",
  sun: "render",
  renderandsun: "render",
  rendersun: "render",
  level: "levels",
  levels: "levels",
  bimlevels: "levels",
  appearance: "appearance",
  theme: "appearance",
  display: "display",
  displaymodes: "display",
  displaymode: "display",
  navigation: "modeling",
  sketchup: "modeling",
  modeling: "modeling",
  modelingaids: "modeling",
  aids: "modeling",
  osnap: "modeling",
  aliases: "aliases",
  alias: "aliases",
  keyboard: "keyboard",
  shortcuts: "keyboard",
};

function normalizeSection(raw: string | undefined): SectionId {
  if (!raw) return "units";
  const compact = raw.toLowerCase().replace(/[^a-z0-9]/g, "");
  const direct = SECTION_ALIASES[compact];
  if (direct) return direct;
  for (const [key, id] of Object.entries(SECTION_ALIASES)) {
    if (compact.includes(key)) return id;
  }
  return "units";
}

/* ------------------------------- styles ------------------------------- */

const S = {
  overlay: {
    position: "fixed", inset: 0, background: "rgba(5,8,12,0.62)", zIndex: 80,
    display: "flex", alignItems: "center", justifyContent: "center",
    backdropFilter: "blur(2px)",
  } as CSSProperties,
  dialog: {
    width: "min(860px, 96vw)", height: "min(620px, 92vh)",
    display: "flex", flexDirection: "column", overflow: "hidden",
    background: "#171b21", border: "1px solid #323b48", borderRadius: "10px",
    boxShadow: "0 24px 70px rgba(0,0,0,0.55)", color: "#d7dee8",
    fontFamily: "'Segoe UI', Inter, system-ui, sans-serif", fontSize: "13px",
  } as CSSProperties,
  header: {
    display: "flex", alignItems: "center", justifyContent: "space-between",
    padding: "10px 14px", background: "#1d232d", borderBottom: "1px solid #2b333f",
  } as CSSProperties,
  body: { display: "flex", flex: 1, minHeight: 0 } as CSSProperties,
  tree: {
    width: "212px", flexShrink: 0, overflowY: "auto", padding: "10px 8px",
    background: "#141920", borderRight: "1px solid #2b333f",
  } as CSSProperties,
  pane: { flex: 1, overflowY: "auto", padding: "16px 20px 20px", minWidth: 0 } as CSSProperties,
  footer: {
    display: "flex", alignItems: "center", gap: "8px", padding: "10px 14px",
    background: "#1d232d", borderTop: "1px solid #2b333f",
  } as CSSProperties,
  groupLabel: {
    display: "flex", alignItems: "center", gap: "4px", width: "100%",
    background: "none", border: "none", color: "#93a1b3", cursor: "pointer",
    fontSize: "11px", fontWeight: 700, letterSpacing: "0.06em", textTransform: "uppercase" as const,
    padding: "8px 6px 5px", textAlign: "left" as const,
  } as CSSProperties,
  treeItemBase: {
    display: "flex", alignItems: "center", gap: "8px", width: "100%",
    background: "none", border: "none", borderLeft: "3px solid transparent",
    color: "#c3cdd9", cursor: "pointer", padding: "6px 8px 6px 10px",
    borderRadius: "0 6px 6px 0", textAlign: "left" as const, fontSize: "13px",
  } as CSSProperties,
  card: {
    background: "#1b212b", border: "1px solid #2b333f", borderRadius: "8px",
    padding: "12px 14px", marginBottom: "12px",
  } as CSSProperties,
  cardTitle: {
    fontSize: "12px", fontWeight: 700, color: "#8fa0b5", letterSpacing: "0.04em",
    textTransform: "uppercase" as const, marginBottom: "10px",
  } as CSSProperties,
  row: {
    display: "flex", alignItems: "center", justifyContent: "space-between",
    gap: "16px", padding: "5px 0",
  } as CSSProperties,
  label: { color: "#c9d3e0", flexShrink: 0 } as CSSProperties,
  hint: { color: "#7e8b9d", fontSize: "12px", lineHeight: 1.45 } as CSSProperties,
  input: {
    background: "#0f141b", border: "1px solid #39434f", borderRadius: "6px",
    color: "#e6edf5", padding: "5px 8px", fontSize: "13px", outline: "none",
  } as CSSProperties,
  select: {
    background: "#0f141b", border: "1px solid #39434f", borderRadius: "6px",
    color: "#e6edf5", padding: "5px 8px", fontSize: "13px", outline: "none", minWidth: "150px",
  } as CSSProperties,
  btn: {
    display: "inline-flex", alignItems: "center", gap: "6px", cursor: "pointer",
    background: "#232b36", border: "1px solid #3a4452", color: "#d7dee8",
    borderRadius: "7px", padding: "7px 12px", fontSize: "13px",
  } as CSSProperties,
  btnPrimary: {
    display: "inline-flex", alignItems: "center", gap: "6px", cursor: "pointer",
    background: "#2563eb", border: "1px solid #2f6fed", color: "#ffffff",
    borderRadius: "7px", padding: "7px 16px", fontSize: "13px", fontWeight: 600,
  } as CSSProperties,
  iconBtn: {
    display: "inline-flex", alignItems: "center", justifyContent: "center", cursor: "pointer",
    background: "transparent", border: "1px solid transparent", borderRadius: "6px",
    color: "#9fb0c3", padding: "5px",
  } as CSSProperties,
};

/* ------------------------- small control helpers ---------------------- */

function Row({ label, children, hint }: { label: string; children: ReactNode; hint?: string }) {
  return (
    <div style={S.row}>
      <span style={S.label}>{label}</span>
      <span style={{ display: "flex", alignItems: "center", gap: "8px" }}>{children}</span>
      {hint ? <span style={{ flexBasis: "100%", ...S.hint }}>{hint}</span> : null}
    </div>
  );
}

function Toggle({ checked, onChange, label }: { checked: boolean; onChange: (v: boolean) => void; label: string }) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={label}
      onClick={() => onChange(!checked)}
      style={{
        width: "38px", height: "21px", borderRadius: "999px", border: "1px solid #3a4452",
        background: checked ? "#2563eb" : "#2a323e", position: "relative", cursor: "pointer", padding: 0,
      }}
    >
      <span
        style={{
          position: "absolute", top: "2px", left: checked ? "19px" : "2px",
          width: "15px", height: "15px", borderRadius: "50%", background: "#ffffff",
          transition: "left 0.12s ease",
        }}
      />
    </button>
  );
}

function SliderRow(props: {
  label: string;
  value: number;
  min: number;
  max: number;
  step: number;
  unit?: string;
  digits?: number;
  onChange: (v: number) => void;
}) {
  const digits = props.digits ?? (props.step >= 1 ? 0 : 2);
  return (
    <Row label={props.label}>
      <input
        type="range"
        min={props.min}
        max={props.max}
        step={props.step}
        value={props.value}
        onChange={(e) => props.onChange(Number(e.target.value))}
        style={{ width: "190px", accentColor: "#4da3ff" }}
        aria-label={props.label}
      />
      <input
        type="number"
        min={props.min}
        max={props.max}
        step={props.step}
        value={Number(props.value.toFixed(digits))}
        onChange={(e) => {
          const v = Number(e.target.value);
          if (Number.isFinite(v)) props.onChange(Math.min(props.max, Math.max(props.min, v)));
        }}
        style={{ ...S.input, width: "76px" }}
        aria-label={`${props.label} value`}
      />
      {props.unit ? <span style={{ color: "#7e8b9d", width: "18px" }}>{props.unit}</span> : null}
    </Row>
  );
}

function NumberRow(props: {
  label: string;
  value: number;
  min?: number;
  max?: number;
  step?: number;
  width?: string;
  onChange: (v: number) => void;
}) {
  return (
    <Row label={props.label}>
      <input
        type="number"
        min={props.min}
        max={props.max}
        step={props.step ?? 1}
        value={props.value}
        onChange={(e) => {
          const v = Number(e.target.value);
          if (Number.isFinite(v)) props.onChange(v);
        }}
        style={{ ...S.input, width: props.width ?? "110px" }}
        aria-label={props.label}
      />
    </Row>
  );
}

function ColorRow({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
  return (
    <Row label={label}>
      <input
        type="color"
        value={value}
        onChange={(e) => onChange(e.target.value)}
        style={{ width: "44px", height: "28px", border: "1px solid #39434f", borderRadius: "6px", background: "#0f141b", padding: "2px", cursor: "pointer" }}
        aria-label={label}
      />
      <code style={{ color: "#9fb0c3", fontSize: "12px", width: "78px" }}>{value}</code>
    </Row>
  );
}

function cloneOptions(opts: RhinoOptionsState): RhinoOptionsState {
  return JSON.parse(JSON.stringify(opts)) as RhinoOptionsState;
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

function mergeOptionsFile(parsed: unknown): RhinoOptionsState | null {
  if (!isRecord(parsed)) return null;
  const merged = cloneOptions(DEFAULT_RHINO_OPTIONS) as unknown as Record<string, unknown>;
  const mergeInto = (target: Record<string, unknown>, source: Record<string, unknown>) => {
    for (const [key, value] of Object.entries(source)) {
      const current = target[key];
      if (isRecord(current) && isRecord(value)) mergeInto(current, value);
      else if (value !== undefined) {
        target[key] = isRecord(value) || Array.isArray(value)
          ? (JSON.parse(JSON.stringify(value)) as unknown)
          : value;
      }
    }
  };
  mergeInto(merged, parsed);
  const next = merged as unknown as RhinoOptionsState;
  const units: RhinoUnitSystem[] = ["mm", "cm", "m", "ft", "in"];
  if (!units.includes(next.units)) next.units = "m";
  if (!next.appearance || typeof next.appearance !== "object") {
    next.appearance = { ...DEFAULT_RHINO_OPTIONS.appearance };
  }
  if (next.appearance.language !== "en" && next.appearance.language !== "zh-CN") {
    next.appearance.language = "en";
  }
  return next;
}

const DISPLAY_MODE_CARDS: { id: string; label: string; blurb: string; swatch: string }[] = [
  { id: "wireframe", label: "Wireframe", blurb: "Edges only", swatch: "#2b3542" },
  { id: "shaded", label: "Shaded", blurb: "Flat shaded + edges", swatch: "#8d99a8" },
  { id: "ghosted", label: "Ghosted", blurb: "Transparent shaded", swatch: "#5b6a7d" },
  { id: "xray", label: "X-Ray", blurb: "See-through solids", swatch: "#46586e" },
  { id: "rendered", label: "Rendered", blurb: "PBR + sun shadows", swatch: "#b07d4f" },
  { id: "arctic", label: "Arctic", blurb: "White-model maquette", swatch: "#eef1f5" },
  { id: "technical", label: "Technical", blurb: "Drafting drawing", swatch: "#dfe5ec" },
  { id: "pen", label: "Pen", blurb: "Hand-drawn sketch", swatch: "#f6f1e6" },
];

/* ------------------------------- component ---------------------------- */

export default function RhinoOptionsModal({
  open,
  initialSection,
  options,
  onChange,
  onResetDefaults,
  onClose,
}: RhinoOptionsModalProps) {
  const lang: AppLanguage = options.appearance?.language === "zh-CN" ? "zh-CN" : "en";
  const tr = (key: string, fallback?: string): string => t(lang, key, fallback);
  const BIM_MODE_LABEL = lang === "zh-CN" ? "BIM / 建筑模式 (可选)" : "BIM / Arch Mode (Optional)";

  const [section, setSection] = useState<SectionId>(() => normalizeSection(initialSection));
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [modePreview, setModePreview] = useState("rendered");
  const interactionProfile = useViewportInteractionProfile();
  const faceSplit=useSuperLineFaceSplitPreference();
  const faceSplitLabel=lang==="zh-CN" ? "SuperLine 矩形分面（实验）" : "SuperLine rectangle split (experimental)";
  const cutPreference = useWallCutPreference();
  const cutLabel = lang === "zh-CN" ? "操作轴切割（试验）" : "Gumball Cut (experimental)";
  const [bimMode, setBimMode] = useState<boolean>(() => loadBimMode());
  const [newAlias, setNewAlias] = useState("");
  const [newMacro, setNewMacro] = useState("");
  const [feedback, setFeedback] = useState<string | null>(null);
  const dialogRef = useRef<HTMLDivElement>(null);
  const fileRef = useRef<HTMLInputElement | null>(null);
  const aliasTxtFileRef = useRef<HTMLInputElement | null>(null);
  const [gfx, setGfx] = useState<GraphicsQualitySettings>(() => loadGraphicsQuality());

  // Persist + broadcast graphics quality (resolution / LOD / clouds / UI scale)
  // so Viewport3D and App apply it immediately in real time.
  const updateGfx = (next: GraphicsQualitySettings) => {
    setGfx(next);
    saveGraphicsQuality(next);
    window.dispatchEvent(new CustomEvent(GRAPHICS_QUALITY_EVENT, { detail: next }));
  };

  // Keep the checkbox in sync with the Arch Inspector's BIM toggle.
  useEffect(() => {
    const onBimChanged = () => setBimMode(loadBimMode());
    window.addEventListener(BIM_MODE_EVENT, onBimChanged);
    return () => window.removeEventListener(BIM_MODE_EVENT, onBimChanged);
  }, []);

  const setBimModePersisted = (enabled: boolean) => {
    setBimMode(enabled);
    saveBimMode(enabled);
  };

  useEffect(() => {
    if (open) {
      setSection(normalizeSection(initialSection));
      setFeedback(null);
    }
  }, [open, initialSection]);

  useEffect(() => {
    if (!open) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") onClose();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [open, onClose]);

  useLayoutEffect(() => {
    if (!open) return;
    const previous = document.activeElement;
    dialogRef.current?.focus();
    return () => {
      if (previous instanceof HTMLElement && previous.isConnected) previous.focus();
    };
  }, [open]);

  if (!open) return null;

  const patch = (next: RhinoOptionsState) => onChange(next);

  const setUnits = (units: RhinoUnitSystem) => patch({ ...options, units });
  const setPrecision = (displayPrecision: number) =>
    patch({ ...options, displayPrecision: Math.min(4, Math.max(0, Math.round(displayPrecision))) });
  const patchGrid = (grid: Partial<RhinoOptionsState["grid"]>) =>
    patch({ ...options, grid: { ...options.grid, ...grid } });
  const patchAppearance = (appearance: Partial<RhinoOptionsState["appearance"]>) =>
    patch({ ...options, appearance: { ...options.appearance, ...appearance } });
  const patchRender = (render: Partial<RhinoOptionsState["render"]>) =>
    patch({ ...options, render: { ...options.render, ...render } });
  const patchOverrides = (displayOverrides: Partial<RhinoOptionsState["displayOverrides"]>) =>
    patch({ ...options, displayOverrides: { ...options.displayOverrides, ...displayOverrides } });
  const patchAids = (modelingAids: Partial<RhinoOptionsState["modelingAids"]>) =>
    patch({ ...options, modelingAids: { ...options.modelingAids, ...modelingAids } });

  const applySunPreset = (elevation: number, azimuth: number) =>
    patchRender({ sunElevationDeg: elevation, sunAzimuthDeg: azimuth });

  const handleOk = () => {
    saveRhinoOptions(options);
    setFeedback(tr("options.saved", "Options saved."));
    onClose();
  };

  const handleExport = () => {
    const blob = new Blob([JSON.stringify(options, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "tomo3d-options.json";
    document.body.appendChild(a);
    a.click();
    a.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    setFeedback(`${tr("options.exportedPrefix", "Exported")} tomo3d-options.json`);
  };

  const handleImportFile = (file: File | undefined) => {
    if (!file) return;
    void file.text().then((text) => {
      try {
        const merged = mergeOptionsFile(JSON.parse(text) as unknown);
        if (!merged) {
          setFeedback(tr("options.importFailedObject", "Import failed: file is not a Rhino options JSON object."));
          return;
        }
        patch(merged);
        saveRhinoOptions(merged);
        setFeedback(`${tr("options.importedPrefix", "Imported options from")} ${file.name}.`);
      } catch {
        setFeedback(tr("options.importFailedParse", "Import failed: could not parse JSON file."));
      }
    });
  };

  const addAlias = () => {
    const alias = newAlias.trim();
    const macro = newMacro.trim();
    if (!alias || !macro) {
      setFeedback(tr("options.aliasBothRequired", "Enter both an alias and its macro / command."));
      return;
    }
    patch({ ...options, customAliases: { ...options.customAliases, [alias]: macro } });
    setNewAlias("");
    setNewMacro("");
    setFeedback(`${tr("options.aliasWord", "Alias")} "${alias}" ${tr("options.addedSuffix", "added.")}`);
  };

  const deleteAlias = (alias: string) => {
    const nextAliases = { ...options.customAliases };
    delete nextAliases[alias];
    patch({ ...options, customAliases: nextAliases });
  };

  const handleExportAliasesTxt = () => {
    const blob = new Blob([formatRhinoAliasText(options.customAliases)], { type: "text/plain" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "tomo3d-aliases.txt";
    document.body.appendChild(a);
    a.click();
    a.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    setFeedback(`${tr("options.exportedPrefix", "Exported")} tomo3d-aliases.txt`);
  };

  const handleImportAliasesTxt = (file: File | undefined) => {
    if (!file) return;
    void file.text().then((text) => {
      const parsed = parseRhinoAliasText(text);
      const count = Object.keys(parsed).length;
      if (count === 0) {
        setFeedback(tr("options.aliases.importTxtFailed", "Import failed: no aliases found in the .txt file."));
        return;
      }
      const merged = { ...options, customAliases: { ...options.customAliases, ...parsed } };
      patch(merged);
      saveRhinoOptions(merged);
      setFeedback(
        `${tr("options.aliases.importedTxtPrefix", "Imported")} ${count} ${tr("options.aliases.aliasesWord", "aliases")} ${tr("options.importedFromSuffix", "from")} ${file.name}.`,
      );
    });
  };

  const aliasEntries = Object.entries(options.customAliases);

  /* ----------------------------- panes ----------------------------- */

  const paneUnits = (
    <>
      <div style={S.card}>
        <div style={S.cardTitle}>{tr("options.units.title", "Document Units")}</div>
        <Row label={tr("options.units.system", "Unit system")}>
          <select
            value={options.units}
            onChange={(e) => setUnits(e.target.value as RhinoUnitSystem)}
            style={S.select}
            aria-label={tr("options.units.system", "Unit system")}
          >
            <option value="mm">{tr("options.units.mm", "Millimeters (mm)")}</option>
            <option value="cm">{tr("options.units.cm", "Centimeters (cm)")}</option>
            <option value="m">{tr("options.units.m", "Meters (m)")}</option>
            <option value="ft">{tr("options.units.ft", "Feet (ft)")}</option>
            <option value="in">{tr("options.units.in", "Inches (in)")}</option>
          </select>
        </Row>
        <Row label={tr("options.units.precision", "Display precision")}>
          <select
            value={options.displayPrecision}
            onChange={(e) => setPrecision(Number(e.target.value))}
            style={S.select}
            aria-label={tr("options.units.precision", "Display precision")}
          >
            {[0, 1, 2, 3, 4].map((n) => (
              <option key={n} value={n}>{n} {tr(n === 1 ? "options.units.decimal" : "options.units.decimals", n === 1 ? "decimal" : "decimals")}</option>
            ))}
          </select>
        </Row>
        <p style={S.hint}>
          {tr("options.units.hint", "Model geometry is stored in metres; the Arch Inspector converts dimensions, areas (suffix²) and volumes (suffix³) into this display unit automatically.")}
        </p>
      </div>
    </>
  );

  const paneGrid = (
    <>
      <div style={S.card}>
        <div style={S.cardTitle}>{tr("options.grid.title", "Construction Grid")}</div>
        <NumberRow label={tr("options.grid.count", "Grid count (divisions)")} value={options.grid.count} min={10} max={400} step={10}
          onChange={(v) => patchGrid({ count: Math.round(v) })} />
        <NumberRow label={tr("options.grid.minorSpacing", "Minor spacing")} value={options.grid.minorSpacing} min={0.05} step={0.1}
          onChange={(v) => patchGrid({ minorSpacing: v })} />
        <NumberRow label={tr("options.grid.majorEvery", "Major line every N")} value={options.grid.majorEvery} min={1} max={50} step={1}
          onChange={(v) => patchGrid({ majorEvery: Math.max(1, Math.round(v)) })} />
        <Row label={tr("options.grid.showGrid", "Show grid")}>
          <Toggle label={tr("options.grid.showGrid", "Show grid")} checked={options.grid.showGrid} onChange={(v) => patchGrid({ showGrid: v })} />
        </Row>
        <Row label={tr("options.grid.showAxes", "Show axes")}>
          <Toggle label={tr("options.grid.showAxes", "Show axes")} checked={options.grid.showAxes} onChange={(v) => patchGrid({ showAxes: v })} />
        </Row>
        <p style={S.hint}>{tr("options.grid.hint", "Grid spacing, extent and visibility update the viewport live.")}</p>
      </div>
    </>
  );

  const segStyle = (active: boolean): CSSProperties => ({
    cursor: "pointer",
    borderRadius: "6px",
    padding: "5px 10px",
    fontSize: "12px",
    fontWeight: active ? 700 : 500,
    color: active ? "#ffffff" : "#c3cdd9",
    background: active ? "#2563eb" : "#141a22",
    border: active ? "1px solid #4da3ff" : "1px solid #39434f",
  });
  const segWrap: CSSProperties = { display: "inline-flex", flexWrap: "wrap", gap: "6px" };

  const GFX_PRESETS: { id: GraphicsQualityPreset; label: string }[] = [
    { id: "low", label: lang === "zh-CN" ? "Low 省电" : "Low" },
    { id: "medium", label: lang === "zh-CN" ? "Medium 均衡" : "Medium" },
    { id: "high", label: lang === "zh-CN" ? "High 建筑精模" : "High" },
    { id: "ultra", label: lang === "zh-CN" ? "Ultra 影视级" : "Ultra" },
  ];

  const paneRender = (
    <>
      <div style={S.card}>
        <div style={S.cardTitle}>{lang === "zh-CN" ? "画质与渲染引擎 / Graphics Quality & LOD" : "Graphics Quality & LOD"}</div>
        <Row label={lang === "zh-CN" ? "画质预设" : "Quality preset"}>
          <span style={segWrap}>
            {GFX_PRESETS.map((p) => (
              <button
                key={p.id}
                type="button"
                aria-pressed={gfx.preset === p.id}
                style={segStyle(gfx.preset === p.id)}
                onClick={() => updateGfx({ ...QUALITY_PRESETS[p.id], uiScale: gfx.uiScale })}
              >
                {p.label}
              </button>
            ))}
          </span>
        </Row>
        <Row label={lang === "zh-CN" ? "渲染分辨率缩放" : "Render resolution scale"}>
          <span style={segWrap}>
            {[0.5, 0.75, 1, 1.25, 1.5, 2].map((s) => (
              <button
                key={s}
                type="button"
                aria-pressed={gfx.renderScale === s}
                style={segStyle(gfx.renderScale === s)}
                onClick={() => updateGfx({ ...gfx, renderScale: s })}
              >
                {Math.round(s * 100)}%
              </button>
            ))}
          </span>
        </Row>
        <Row label={lang === "zh-CN" ? "操作时降低渲染分辨率" : "Lower render resolution while orbiting"}>
          <Toggle
            label={lang === "zh-CN" ? "动态降采样" : "Dynamic resolution"}
            checked={gfx.dynamicResolution}
            onChange={(v) => updateGfx({ ...gfx, dynamicResolution: v })}
          />
        </Row>
        <Row label={lang === "zh-CN" ? "阴影贴图分辨率" : "Shadow map resolution"}>
          <span style={segWrap}>
            {([0, 1024, 2048, 4096] as const).map((s) => (
              <button
                key={s}
                type="button"
                aria-pressed={gfx.shadowMapSize === s}
                style={segStyle(gfx.shadowMapSize === s)}
                onClick={() => updateGfx({ ...gfx, shadowMapSize: s })}
              >
                {s === 0 ? (lang === "zh-CN" ? "关闭" : "Off") : s}
              </button>
            ))}
          </span>
        </Row>
        <Row label={lang === "zh-CN" ? "自适应 LOD 与小特征剔除" : "Adaptive LOD & small-feature culling"}>
          <Toggle
            label={lang === "zh-CN" ? "自适应 LOD" : "Adaptive LOD"}
            checked={gfx.lodEnabled}
            onChange={(v) => updateGfx({ ...gfx, lodEnabled: v })}
          />
        </Row>
        <SliderRow
          label={lang === "zh-CN" ? "LOD 边缘剔除阈值" : "LOD edge cull threshold"}
          value={gfx.lodEdgeCullPx}
          min={4}
          max={64}
          step={1}
          unit="px"
          onChange={(v) => updateGfx({ ...gfx, lodEdgeCullPx: Math.round(v) })}
        />
        <Row label={lang === "zh-CN" ? "程序化体积云天空盒" : "Volumetric clouds & atmospheric sky"}>
          <Toggle
            label={lang === "zh-CN" ? "体积云" : "Volumetric clouds"}
            checked={gfx.volumetricClouds}
            onChange={(v) => updateGfx({ ...gfx, volumetricClouds: v })}
          />
        </Row>
        <SliderRow
          label={lang === "zh-CN" ? "云量覆盖" : "Cloud coverage"}
          value={gfx.cloudCoverage}
          min={0}
          max={1}
          step={0.01}
          onChange={(v) => updateGfx({ ...gfx, cloudCoverage: v })}
        />
        <SliderRow
          label={lang === "zh-CN" ? "云层漂移速度" : "Cloud drift speed"}
          value={gfx.cloudSpeed}
          min={0}
          max={2}
          step={0.05}
          onChange={(v) => updateGfx({ ...gfx, cloudSpeed: v })}
        />
        <p style={S.hint}>
          {lang === "zh-CN"
            ? "画质设置实时应用到视口：分辨率、阴影、远景 LOD、体积云与界面缩放即时生效。"
            : "Graphics settings apply to the viewport live: resolution, shadows, distance LOD, volumetric clouds and UI scale update immediately."}
        </p>
      </div>
      <div style={S.card}>
        <div style={S.cardTitle}>{tr("options.render.title", "Sun Study — Directional Light")}</div>
        <SliderRow label={tr("options.render.elevation", "Sun Elevation")} value={options.render.sunElevationDeg} min={5} max={85} step={1} unit="°"
          onChange={(v) => patchRender({ sunElevationDeg: v })} />
        <SliderRow label={tr("options.render.azimuth", "Sun Azimuth")} value={options.render.sunAzimuthDeg} min={0} max={360} step={1} unit="°"
          onChange={(v) => patchRender({ sunAzimuthDeg: v })} />
        <Row label={tr("options.render.timeOfDay", "Time of day")}>
          <span style={{ display: "inline-flex", gap: "6px", flexWrap: "wrap" }}>
            <button type="button" style={S.btn} onClick={() => applySunPreset(18, 95)}>
              <Clock size={13} /> {tr("options.render.morning", "Morning 08:30")}
            </button>
            <button type="button" style={S.btn} onClick={() => applySunPreset(68, 180)}>
              <Clock size={13} /> {tr("options.render.noon", "Noon 12:00")}
            </button>
            <button type="button" style={S.btn} onClick={() => applySunPreset(12, 265)}>
              <Clock size={13} /> {tr("options.render.goldenHour", "Golden Hour 16:30")}
            </button>
          </span>
        </Row>
      </div>
      <div style={S.card}>
        <div style={S.cardTitle}>{tr("options.render.viewTitle", "Rendered View")}</div>
        <SliderRow label={tr("options.render.sunIntensity", "Sun Intensity")} value={options.render.sunIntensity} min={0} max={4} step={0.1}
          onChange={(v) => patchRender({ sunIntensity: v })} />
        <SliderRow label={tr("options.render.ambientIntensity", "Ambient Intensity")} value={options.render.ambientIntensity} min={0} max={2} step={0.05}
          onChange={(v) => patchRender({ ambientIntensity: v })} />
        <SliderRow label={tr("options.render.exposure", "Exposure")} value={options.render.exposure} min={0.2} max={2.5} step={0.05}
          onChange={(v) => patchRender({ exposure: v })} />
        <Row label={tr("options.render.shadows", "Shadows")}>
          <Toggle label={tr("options.render.shadows", "Shadows")} checked={options.render.shadowsEnabled}
            onChange={(v) => patchRender({ shadowsEnabled: v })} />
        </Row>
        <Row label={tr("options.render.groundShadow", "Ground shadow catcher plane")}>
          <Toggle label={tr("options.render.groundShadowAria", "Ground shadow catcher")} checked={options.render.groundShadowPlane}
            onChange={(v) => patchRender({ groundShadowPlane: v })} />
        </Row>
        <Row label={tr("options.render.envStyle", "Environment style")}>
          <select value={options.render.envStyle}
            onChange={(e) => patchRender({ envStyle: e.target.value as RhinoOptionsState["render"]["envStyle"] })}
            style={S.select} aria-label={tr("options.render.envStyle", "Environment style")}>
            <option value="studio">{tr("options.render.envStudio", "Studio")}</option>
            <option value="sky">{tr("options.render.envSky", "Clear Sky")}</option>
            <option value="overcast">{tr("options.render.envOvercast", "Overcast")}</option>
          </select>
        </Row>
      </div>
    </>
  );

  const paneLevels = (
    <div style={S.card}>
      <div style={S.cardTitle}>{tr("options.levels.title", "Building Levels (BIM)")}</div>
      {DEFAULT_ARCH_LEVELS.length === 0 ? (
        <p style={S.hint}>
          {tr("options.levels.empty", "No levels in this document. New projects start with no floors; enable BIM / Arch Mode in the Properties panel to add levels with \"+ Add Level\".")}
        </p>
      ) : (
        <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "13px" }}>
          <thead>
            <tr style={{ color: "#8fa0b5", textAlign: "left" }}>
              <th style={{ padding: "6px 8px", borderBottom: "1px solid #2b333f" }}>{tr("options.levels.level", "Level")}</th>
              <th style={{ padding: "6px 8px", borderBottom: "1px solid #2b333f" }}>{tr("options.levels.elevation", "Elevation")}</th>
              <th style={{ padding: "6px 8px", borderBottom: "1px solid #2b333f" }}>{tr("options.levels.storyHeight", "Story height")}</th>
            </tr>
          </thead>
          <tbody>
            {DEFAULT_ARCH_LEVELS.map((level) => (
              <tr key={level.id}>
                <td style={{ padding: "7px 8px", borderBottom: "1px solid #232b36" }}>{level.name}</td>
                <td style={{ padding: "7px 8px", borderBottom: "1px solid #232b36" }}>
                  {level.elevation.toFixed(1)} m
                </td>
                <td style={{ padding: "7px 8px", borderBottom: "1px solid #232b36" }}>
                  {level.storyHeight.toFixed(1)} m
                </td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
      <p style={{ ...S.hint, marginTop: "10px" }}>
        {tr("options.levels.hint", "Levels are opt-in BIM data. Objects reference a level in the Properties panel (BIM mode), and the Building Schedule groups areas by level.")}
      </p>
    </div>
  );

  const UI_SCALE_OPTIONS: { value: number; label: string }[] = [
    { value: 0, label: lang === "zh-CN" ? "自动 Auto (2K/4K)" : "Auto (2K/4K)" },
    { value: 1.0, label: "100%" },
    { value: 1.15, label: "115%" },
    { value: 1.25, label: "125%" },
    { value: 1.4, label: "140%" },
  ];

  const paneAppearance = (
    <>
      <div style={S.card}>
        <div style={S.cardTitle}>
          {lang === "zh-CN" ? "高分屏 UI 缩放 / High-DPI Display Scaling (2K / 4K)" : "High-DPI Display Scaling (2K / 4K)"}
        </div>
        <Row label={lang === "zh-CN" ? "界面缩放比例" : "Interface scale"}>
          <span style={segWrap}>
            {UI_SCALE_OPTIONS.map((o) => (
              <button
                key={o.value}
                type="button"
                aria-pressed={gfx.uiScale === o.value}
                style={segStyle(gfx.uiScale === o.value)}
                onClick={() => updateGfx({ ...gfx, uiScale: o.value })}
              >
                {o.label}
              </button>
            ))}
          </span>
        </Row>
        <p style={S.hint}>
          {lang === "zh-CN"
            ? "自动会按屏幕宽度适配 2K/4K 与超宽屏；也可手动固定缩放，一键放大整个 TOMO3D 界面。"
            : "Auto adapts to 2K/4K and ultrawide monitors by viewport width; pick a fixed scale to resize the whole TOMO3D interface in one click."}
        </p>
      </div>
      <div style={S.card}>
        <div style={S.cardTitle}>{tr("options.appearance.title", "Appearance")}</div>
      <Row label="Language / 语言" hint={tr("options.appearance.languageHint", "Interface language — applies live to the top bar, sidebar flyouts, command bar, inspector and status bar.")}>
        <select value={lang}
          onChange={(e) => patchAppearance({ language: e.target.value as AppLanguage })}
          style={S.select} aria-label={tr("options.appearance.language", "Language")}>
          <option value="en">English</option>
          <option value="zh-CN">简体中文</option>
        </select>
      </Row>
      <Row
        label={BIM_MODE_LABEL}
        hint={tr(
          "options.appearance.bimModeHint",
          "Off by default: the Properties panel shows generic Rhino object properties. Turn on to reveal BIM category, levels, marks and the building schedule.",
        )}
      >
        <label style={{ display: "inline-flex", alignItems: "center", gap: "6px", cursor: "pointer" }}>
          <input
            type="checkbox"
            checked={bimMode}
            onChange={(e) => setBimModePersisted(e.target.checked)}
            style={{ width: "16px", height: "16px", accentColor: "#4da3ff", cursor: "pointer" }}
            aria-label={BIM_MODE_LABEL}
          />
          <Building2 size={14} style={{ color: bimMode ? "#ffb020" : "#8fa0b5" }} />
          <span style={{ color: "#c9d3e0", fontSize: "13px" }}>
            {bimMode ? (lang === "zh-CN" ? "开" : "On") : (lang === "zh-CN" ? "关" : "Off")}
          </span>
        </label>
      </Row>
      <Row label={tr("options.appearance.theme", "Theme")}>
        <select value={options.appearance.theme}
          onChange={(e) => patchAppearance({ theme: e.target.value as RhinoOptionsState["appearance"]["theme"] })}
          style={S.select} aria-label={tr("options.appearance.theme", "Theme")}>
          <option value="rhino-dark">{tr("options.appearance.themeDark", "Rhino Dark")}</option>
          <option value="rhino-light">{tr("options.appearance.themeLight", "Studio Light")}</option>
        </select>
      </Row>
      <ColorRow label={tr("options.appearance.viewportTop", "Viewport background (top)")} value={options.appearance.viewportBgTop}
        onChange={(v) => patchAppearance({ viewportBgTop: v })} />
      <ColorRow label={tr("options.appearance.viewportBottom", "Viewport background (bottom)")} value={options.appearance.viewportBgBottom}
        onChange={(v) => patchAppearance({ viewportBgBottom: v })} />
      <ColorRow label={tr("options.appearance.selectionColor", "Selection gold")} value={options.appearance.selectionColor}
        onChange={(v) => patchAppearance({ selectionColor: v })} />
      <ColorRow label={tr("options.appearance.subObjectColor", "Sub-object highlight")} value={options.appearance.subObjectColor}
        onChange={(v) => patchAppearance({ subObjectColor: v })} />
      <ColorRow label={tr("options.appearance.accentColor", "Accent color")} value={options.appearance.accentColor}
        onChange={(v) => patchAppearance({ accentColor: v })} />
      </div>
    </>
  );

  const paneDisplay = (
    <>
      <div style={S.card}>
        <div style={S.cardTitle}>{tr("options.display.previewTitle", "Display Mode Preview")}</div>
        <div style={{ display: "grid", gridTemplateColumns: "repeat(4, 1fr)", gap: "8px" }}>
          {DISPLAY_MODE_CARDS.map((mode) => {
            const active = modePreview === mode.id;
            return (
              <button
                key={mode.id}
                type="button"
                onClick={() => setModePreview(mode.id)}
                aria-pressed={active}
                style={{
                  cursor: "pointer", textAlign: "left", borderRadius: "8px", padding: "8px",
                  background: active ? "#24304a" : "#141a22",
                  border: active ? "1px solid #4da3ff" : "1px solid #2b333f", color: "#d7dee8",
                }}
              >
                <span style={{ display: "block", height: "34px", borderRadius: "5px", background: mode.swatch, marginBottom: "6px" }} />
                <span style={{ display: "block", fontWeight: 600, fontSize: "12px" }}>{tr(`options.displayMode.${mode.id}.label`, mode.label)}</span>
                <span style={{ display: "block", color: "#7e8b9d", fontSize: "11px" }}>{tr(`options.displayMode.${mode.id}.blurb`, mode.blurb)}</span>
              </button>
            );
          })}
        </div>
        <p style={{ ...S.hint, marginTop: "8px" }}>
          {tr("options.display.hint", "The active viewport mode is switched from the viewport toolbar; the overrides below apply to rendered / arctic / technical / pen shading.")}
        </p>
      </div>
      <div style={S.card}>
        <div style={S.cardTitle}>{tr("options.display.overridesTitle", "Display Overrides")}</div>
        <Row label={tr("options.display.showEdges", "Show edges")}>
          <Toggle label={tr("options.display.showEdges", "Show edges")} checked={options.displayOverrides.showEdges}
            onChange={(v) => patchOverrides({ showEdges: v })} />
        </Row>
        <Row label={tr("options.display.showIsocurves", "Show isocurves")}>
          <Toggle label={tr("options.display.showIsocurves", "Show isocurves")} checked={options.displayOverrides.showIsocurves}
            onChange={(v) => patchOverrides({ showIsocurves: v })} />
        </Row>
        <SliderRow label={tr("options.display.edgeOpacity", "Edge opacity")} value={options.displayOverrides.edgeOpacity} min={0} max={1} step={0.05}
          onChange={(v) => patchOverrides({ edgeOpacity: v })} />
        <SliderRow label={tr("options.display.arcticAmbient", "Arctic ambient strength")} value={options.displayOverrides.arcticAmbientStrength}
          min={0} max={1.5} step={0.05} onChange={(v) => patchOverrides({ arcticAmbientStrength: v })} />
        <ColorRow label={tr("options.display.penPaper", "Pen paper color")} value={options.displayOverrides.penPaperColor}
          onChange={(v) => patchOverrides({ penPaperColor: v })} />
        <ColorRow label={tr("options.display.technicalBg", "Technical background")} value={options.displayOverrides.technicalBgColor}
          onChange={(v) => patchOverrides({ technicalBgColor: v })} />
      </div>
    </>
  );

  const paneModeling = (
    <div style={S.card}>
      <div style={S.cardTitle}>{tr("options.modeling.title", "Modeling Aids")}</div>
      <Row label={lang === "zh-CN" ? "视图操作习惯" : "Viewport navigation"}
        hint={lang === "zh-CN"
          ? "透视图中，Rhino 用右键拖动旋转，SketchUp 用中键拖动旋转。按住 Shift 拖动可平移。切换立即生效，不改变模型。"
          : "Orbit in perspective with the right button (Rhino) or middle button (SketchUp). Hold Shift to pan. Applies immediately without changing the model."}>
        <select style={S.select} value={interactionProfile}
          aria-label={lang === "zh-CN" ? "视图操作习惯" : "Viewport navigation"}
          onChange={(e) => {
            const saved = setViewportInteractionProfile(e.target.value === "sketchup" ? "sketchup" : "rhino");
            setFeedback(saved ? null : lang === "zh-CN" ? "无法保存操作习惯，仅本次生效。" : "Navigation preference applies to this session only.");
          }}>
          <option value="rhino">Rhino</option>
          <option value="sketchup">SketchUp</option>
        </select>
      </Row>
      {interactionProfile==="sketchup"&&<Row label={faceSplitLabel} hint={lang==="zh-CN"
        ? "在未裁切的单透视图中，用 SuperLine 在新矩形的两条对边各点一下，再按 P 分别推拉。启用后新建的矩形可能需要用新版工程格式保存。"
        : "In unclipped single Perspective, click opposite edges of a new rectangle with SuperLine, then use P on either face. New rectangles may use a newer project file format."}>
        <Toggle label={faceSplitLabel} checked={faceSplit.enabled} onChange={enabled=>{
          const saved=setSuperLineFaceSplitEnabled(enabled);
          setFeedback(saved?null:(lang==="zh-CN"?"无法保存 SuperLine 分面设置。":"Cannot save the SuperLine split preference."));
        }}/>
      </Row>}
      <NumberRow label={tr("options.modeling.gridSnapStep", "Grid snap step")} value={options.modelingAids.gridSnapStep} min={0.01} step={0.1}
        onChange={(v) => patchAids({ gridSnapStep: v })} />
      <Row label={tr("options.modeling.orthoAngle", "Ortho snap angle")}>
        <select value={options.modelingAids.orthoAngleDeg}
          onChange={(e) => patchAids({ orthoAngleDeg: Number(e.target.value) })}
          style={S.select} aria-label={tr("options.modeling.orthoAngle", "Ortho snap angle")}>
          {[15, 30, 45, 90].map((n) => (
            <option key={n} value={n}>{n}°</option>
          ))}
        </select>
      </Row>
      <SliderRow label={tr("options.modeling.osnapRadius", "Osnap hit radius")} value={options.modelingAids.osnapRadiusPx} min={8} max={24} step={1} unit="px"
        onChange={(v) => patchAids({ osnapRadiusPx: Math.round(v) })} />
      <SliderRow label={tr("options.modeling.gumballSize", "Gumball size")} value={options.modelingAids.gumballSize} min={0.5} max={3} step={0.1}
        onChange={(v) => patchAids({ gumballSize: v })} digits={1} />
      <Row label={cutLabel}>
        <Toggle label={cutLabel} checked={cutPreference.enabled} onChange={(enabled) => {
          if (!setWallCutEnabled(enabled)) setFeedback(lang === "zh-CN" ? "无法保存切割设置。" : "Cannot save Cut preference.");
        }} />
      </Row>
      <p style={S.hint}>{lang === "zh-CN"
        ? "本机立即生效。单透视图、世界操作轴：选中网格直墙面上的矩形轮廓，向内拖穿一面墙后确认。暂不支持双向切割。"
        : "Applies immediately on this device. Single Perspective, World Gumball: select a rectangle on a flat mesh wall, drag inward through one wall, then confirm. No two-sided cut."}</p>
      <Row label={tr("options.modeling.pushPullMode", "Default PushPull mode")}>
        <select value={options.modelingAids.pushPullMode}
          onChange={(e) => patchAids({ pushPullMode: e.target.value as RhinoOptionsState["modelingAids"]["pushPullMode"] })}
          style={S.select} aria-label={tr("options.modeling.pushPullMode", "Default PushPull mode")}>
          <option value="extrude">{tr("options.modeling.pushPullExtrude", "Extrude (walls)")}</option>
          <option value="extend">{tr("options.modeling.pushPullExtend", "Extend (move face)")}</option>
        </select>
      </Row>
      <p style={S.hint}>{tr("options.modeling.hint", "Ctrl+Shift+Click a face to sub-object select it, then drag the Gumball (or use the Arch Inspector) to PushPull.")}</p>
    </div>
  );

  const paneAliases = (
    <div style={S.card}>
      <div style={S.cardTitle}>{tr("options.aliases.title", "Custom Aliases")}</div>
      {aliasEntries.length === 0 ? (
        <p style={S.hint}>{tr("options.aliases.empty", "No custom aliases yet. Add one below — e.g. ZE → ZoomExtents.")}</p>
      ) : (
        aliasEntries.map(([alias, macro]) => (
          <div key={alias} style={{ display: "flex", alignItems: "center", gap: "8px", padding: "5px 0", borderBottom: "1px solid #232b36" }}>
            <code style={{ width: "150px", color: "#ffd166", fontWeight: 700 }}>{alias}</code>
            <span style={{ flex: 1, color: "#c9d3e0" }}>{macro}</span>
            <button type="button" style={S.iconBtn} onClick={() => deleteAlias(alias)} aria-label={`${tr("options.delete", "Delete")} ${tr("options.aliasWord", "alias")} ${alias}`}>
              <X size={14} />
            </button>
          </div>
        ))
      )}
      <div style={{ display: "flex", gap: "8px", marginTop: "12px", flexWrap: "wrap" }}>
        <input value={newAlias} onChange={(e) => setNewAlias(e.target.value)}
          placeholder={tr("options.aliases.newPlaceholder", "Alias (e.g. ZE)")} style={{ ...S.input, width: "150px" }} aria-label={tr("options.aliases.newAria", "New alias")} spellCheck={false}
          onKeyDown={(e) => { if (e.key === "Enter") addAlias(); }} />
        <input value={newMacro} onChange={(e) => setNewMacro(e.target.value)}
          placeholder={tr("options.aliases.macroPlaceholder", "Macro / Command (e.g. ZoomExtents)")} style={{ ...S.input, flex: 1, minWidth: "180px" }}
          aria-label={tr("options.aliases.macroAria", "Alias macro or command")} spellCheck={false}
          onKeyDown={(e) => { if (e.key === "Enter") addAlias(); }} />
        <button type="button" style={S.btn} onClick={addAlias}>{tr("options.aliases.add", "Add Alias")}</button>
      </div>
      <div style={{ display: "flex", gap: "8px", marginTop: "10px", flexWrap: "wrap" }}>
        <button type="button" style={S.btn} onClick={() => aliasTxtFileRef.current?.click()}>
          <Upload size={13} /> {tr("options.aliases.importTxt", "Import Rhino .txt")}
        </button>
        <button type="button" style={S.btn} onClick={handleExportAliasesTxt}>
          <Download size={13} /> {tr("options.aliases.exportTxt", "Export .txt")}
        </button>
        <input
          ref={aliasTxtFileRef}
          type="file"
          accept=".txt,text/plain"
          style={{ display: "none" }}
          aria-label={tr("options.aliases.importTxt", "Import Rhino .txt")}
          onChange={(e) => {
            handleImportAliasesTxt(e.target.files?.[0]);
            e.target.value = "";
          }}
        />
      </div>
    </div>
  );

  const KB_GROUP_KEYS: Record<string, string> = {
    General: "options.keyboard.group.general",
    "Modeling Aids": "options.keyboard.group.modeling",
    "View & Display": "options.keyboard.group.view",
    Transform: "options.keyboard.group.transform",
  };
  // Display the active bindings, not a static Rhino reference. Keep each
  // localized description with its key so profile-specific rows cannot shift it.
  const zh = lang === "zh-CN";
  const su = interactionProfile === "sketchup";
  const keyLabel = (id: string, fallback: string) => tr("options.keyboard.desc." + id, fallback);
  const keyboardGroups: { title: string; rows: [string, string][] }[] = [
    { title: "General", rows: [
      ["F1", keyLabel("help", "Help / command reference")],
      ["Esc", keyLabel("escape", "Cancel command / clear sub-object selection")],
      [su ? "Enter" : "Enter / Space", keyLabel("enterSpace", "Accept default / repeat last command")],
      ["Ctrl+B", keyLabel("build", "Build (evaluate Blueprint graph)")],
      ["Ctrl+Z / Ctrl+Y", keyLabel("undoRedo", "Undo / Redo")],
      ["Ctrl+S", keyLabel("save", "Save document")],
    ]},
    { title: "Modeling Aids", rows: [
      ["F3", keyLabel("osnap", "Osnap on/off")],
      ["F7", keyLabel("grid", "Grid on/off")],
      ["F8", keyLabel("ortho", "Ortho on/off")],
      ["F10 / F11", zh ? "显示 / 隐藏控制点" : "PointsOn / PointsOff"],
      ["Ctrl+Shift+Click", keyLabel("subobject", "Select a sub-object")],
      ["Delete", keyLabel("delete", "Delete selected objects")],
    ]},
    { title: "View & Display", rows: [
      ["Ctrl+Shift+E / Ctrl+Shift+S", zh ? "缩放至全部 / 所选对象" : "Zoom extents / zoom selected"],
      [zh ? "滚轮" : "Wheel", zh ? "缩放光标所在视图" : "Zoom the view under the pointer"],
      su ? [zh ? "中键拖动" : "MMB drag", zh ? "旋转视图" : "Orbit"]
        : [zh ? "中键单击" : "MMB click", zh ? "空闲时打开最近使用和常用命令，可搜索命令" : "When idle, open recent and common commands with search"],
      [(su ? "Shift+" : "") + (zh ? "中键拖动" : "MMB drag"), zh ? "平移视图" : "Pan"],
    ]},
    { title: "Transform", rows: [
      ["M / Copy / RO", keyLabel("aliasesMove", "Move · Copy · Rotate (aliases)")],
      ["MI / SC3 / S1", keyLabel("aliasesMirror", "Mirror · Scale · Scale1D (aliases)")],
      ["ArrayLinear / PolarArray", keyLabel("arrays", "Linear / polar arrays")],
      ["Gumball drag", zh ? "移动、旋转或缩放所选对象" : "Move, rotate or scale the selection"],
    ]},
  ];
  if (su) keyboardGroups.unshift({
    title: zh ? "SketchUp · 先单击模型视口" : "SketchUp · Click the model viewport first",
    rows: [
      ["L / R / C", zh ? "SuperLine / 矩形 / 圆" : "SuperLine / Rectangle / Circle"],
      ["M / Q / S", zh ? "移动 / 旋转 / 缩放" : "Move / Rotate / Scale"],
      ["P", zh ? "未裁切单透视图中推拉盒体面或直挤出封盖" : "Push/Pull a box face or extrusion cap in unclipped single Perspective"],
      ["Space", zh ? "取消上述视口工具，空闲时不重复命令" : "Cancel these viewport tools without repeating a command"],
    ],
  });

  const paneKeyboard = (
    <div style={S.card}>
      <div style={S.cardTitle}>{zh ? "快捷键" : "Shortcuts"} · {su ? "SketchUp" : "Rhino"}</div>
      {keyboardGroups.map((group) => {
        const groupKey = KB_GROUP_KEYS[group.title] ?? "";
        return (
          <div key={group.title} style={{ marginBottom: "12px" }}>
            <div style={{ color: "#8fa0b5", fontWeight: 700, fontSize: "12px", marginBottom: "4px" }}>{groupKey ? tr(groupKey, group.title) : group.title}</div>
            <table style={{ width: "100%", borderCollapse: "collapse" }}>
              <tbody>
                {group.rows.map(([key, desc]) => {
                  return (
                    <tr key={key}>
                      <td style={{ padding: "4px 8px 4px 0", width: "170px" }}>
                        <code style={{ background: "#0f141b", border: "1px solid #39434f", borderRadius: "5px", padding: "2px 7px", color: "#ffd166" }}>{key}</code>
                      </td>
                      <td style={{ padding: "4px 0", color: "#c9d3e0" }}>{desc}</td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        );
      })}
    </div>
  );

  const panes: Record<SectionId, ReactNode> = {
    units: paneUnits,
    grid: paneGrid,
    render: paneRender,
    levels: paneLevels,
    appearance: paneAppearance,
    display: paneDisplay,
    modeling: paneModeling,
    aliases: paneAliases,
    keyboard: paneKeyboard,
  };
  const activeItem = TREE.flatMap((g) => g.items).find((i) => i.id === section);

  return (
    <div style={S.overlay} onPointerDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div ref={dialogRef} tabIndex={-1} style={S.dialog} role="dialog" aria-modal="true"
        aria-label={tr("options.group.rhino", "Rhino Options")}
        onKeyDown={event => {
          if (event.key !== "Tab") return;
          const controls = [...event.currentTarget.querySelectorAll<HTMLElement>(
            'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), a[href], [tabindex="0"]',
          )].filter(control => control.getClientRects().length > 0);
          const first = controls[0], last = controls[controls.length - 1];
          if (!first || !last || (event.shiftKey
            ? document.activeElement === first || document.activeElement === event.currentTarget
            : document.activeElement === last)) {
            event.preventDefault();
            (event.shiftKey ? last : first)?.focus();
          }
        }}>
        <div style={S.header}>
          <div>
            <div style={{ fontSize: "16px", fontWeight: 700 }}>{tr("options.title", "Options")}</div>
            <div style={{ color: "#7e8b9d", fontSize: "12px" }}>
              {tr("options.subtitle", "Document Properties · Rhino Options")} — {activeItem ? tr(activeItem.labelKey, activeItem.label) : tr("options.section.units", "Units")}
            </div>
          </div>
          <button type="button" style={S.iconBtn} onClick={onClose} aria-label={tr("options.closeAria", "Close options")}>
            <X size={17} />
          </button>
        </div>

        <div style={S.body}>
          <nav style={S.tree} aria-label={tr("options.sectionsAria", "Options sections")}>
            {TREE.map((group) => {
              const isCollapsed = collapsed[group.group] === true;
              return (
                <div key={group.group}>
                  <button
                    type="button"
                    style={S.groupLabel}
                    aria-expanded={!isCollapsed}
                    onClick={() => setCollapsed((prev) => ({ ...prev, [group.group]: !isCollapsed }))}
                  >
                    {isCollapsed ? <ChevronRight size={13} /> : <ChevronDown size={13} />}
                    {tr(group.groupKey, group.group)}
                  </button>
                  {!isCollapsed && group.items.map((item) => {
                    const active = section === item.id;
                    return (
                      <button
                        key={item.id}
                        type="button"
                        onClick={() => { setSection(item.id); setFeedback(null); }}
                        aria-current={active ? "page" : undefined}
                        style={{
                          ...S.treeItemBase,
                          background: active ? "#24304a" : "transparent",
                          borderLeft: active ? "3px solid #ffb020" : "3px solid transparent",
                          color: active ? "#ffffff" : "#c3cdd9",
                        }}
                      >
                        <span style={{ color: active ? "#ffb020" : "#8fa0b5", display: "inline-flex" }}>
                          {SECTION_ICONS[item.id]}
                        </span>
                        {tr(item.labelKey, item.label)}
                      </button>
                    );
                  })}
                </div>
              );
            })}
          </nav>

          <main style={S.pane}>{panes[section]}</main>
        </div>

        {feedback && (
          <div role="status" style={{ padding: "6px 14px", background: "#131a22", color: "#9fd3a8", fontSize: "12px", borderTop: "1px solid #232b36" }}>
            {feedback}
          </div>
        )}

        <div style={S.footer}>
          <button type="button" style={S.btn} onClick={() => { onResetDefaults(); setFeedback(tr("options.defaultsRestored", "Defaults restored.")); }}>
            <RotateCcw size={14} /> {tr("options.resetDefaults", "Reset Defaults")}
          </button>
          <button type="button" style={S.btn} onClick={() => fileRef.current?.click()}>
            <Upload size={14} /> {tr("options.importJson", "Import .json")}
          </button>
          <button type="button" style={S.btn} onClick={handleExport}>
            <Download size={14} /> {tr("options.exportJson", "Export .json")}
          </button>
          <input
            ref={fileRef}
            type="file"
            accept=".json,application/json"
            style={{ display: "none" }}
            aria-hidden="true"
            onChange={(e) => {
              handleImportFile(e.target.files?.[0]);
              e.target.value = "";
            }}
          />
          <span style={{ flex: 1 }} />
          <button type="button" style={S.btnPrimary} onClick={handleOk}>
            <Check size={15} /> {tr("options.ok", "OK")}
          </button>
        </div>
      </div>
    </div>
  );
}
