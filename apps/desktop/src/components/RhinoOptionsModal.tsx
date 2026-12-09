// Authentic Rhino 8/9 "Options" dialog for OpenRhino-RS.
//
// Left tree navigation (Document Properties / Rhino Options) + right live
// settings pane. Every control edits the controlled `options` state through
// `onChange` immediately (sun sliders move the sun live, grid edits re-grid
// the viewport), `OK` persists via `saveRhinoOptions`, and Reset / Import /
// Export handle the full defaults JSON round-trip.

import { useEffect, useRef, useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import {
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
  Plug,
  RotateCcw,
  Ruler,
  Sun,
  Terminal,
  Upload,
  X,
} from "lucide-react";
import { DEFAULT_ARCH_LEVELS, DEFAULT_RHINO_OPTIONS, saveRhinoOptions } from "../rhino/arch";
import type { RhinoOptionsState, RhinoUnitSystem } from "../types/blueprint";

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
  | "keyboard"
  | "freecad";

interface SectionDef {
  id: SectionId;
  label: string;
}

const TREE: { group: string; items: SectionDef[] }[] = [
  {
    group: "Document Properties",
    items: [
      { id: "units", label: "Units" },
      { id: "grid", label: "Grid" },
      { id: "render", label: "Render & Sun" },
      { id: "levels", label: "Levels (BIM)" },
    ],
  },
  {
    group: "Rhino Options",
    items: [
      { id: "appearance", label: "Appearance" },
      { id: "display", label: "Display Modes" },
      { id: "modeling", label: "Modeling Aids" },
      { id: "aliases", label: "Aliases" },
      { id: "keyboard", label: "Keyboard" },
      { id: "freecad", label: "FreeCAD Bridge" },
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
  freecad: <Plug size={14} />,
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
  modeling: "modeling",
  modelingaids: "modeling",
  aids: "modeling",
  osnap: "modeling",
  aliases: "aliases",
  alias: "aliases",
  keyboard: "keyboard",
  shortcuts: "keyboard",
  freecad: "freecad",
  freecadbridge: "freecad",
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
  return next;
}

const KEYBOARD_GROUPS: { title: string; rows: [string, string][] }[] = [
  {
    title: "General",
    rows: [
      ["F1", "Help / command reference"],
      ["Esc", "Cancel command / clear sub-object selection"],
      ["Enter / Space", "Accept default / repeat last command"],
      ["Ctrl+B", "Build (evaluate Blueprint graph)"],
      ["Ctrl+Z / Ctrl+Y", "Undo / Redo"],
      ["Ctrl+S", "Save document"],
    ],
  },
  {
    title: "Modeling Aids",
    rows: [
      ["F3", "Osnap on/off"],
      ["F7", "Grid on/off"],
      ["F8", "Ortho on/off"],
      ["F10", "Gumball on/off"],
      ["Ctrl+Shift+Click", "Sub-object (face/edge) selection — PushPull"],
      ["Delete", "Delete selected objects / sub-object face"],
    ],
  },
  {
    title: "View & Display",
    rows: [
      ["F6", "Zoom extents (ZE)"],
      ["Ctrl+1…4", "Saved views / display mode presets"],
      ["Alt+Wheel", "Zoom to cursor"],
      ["MMB drag", "Pan view / popup command toolbar (hold)"],
    ],
  },
  {
    title: "Transform",
    rows: [
      ["M / Copy / RO", "Move · Copy · Rotate (aliases)"],
      ["MI / SC / S1", "Mirror · Scale · Scale1D (aliases)"],
      ["Array / PolarArray", "Linear / polar arrays"],
      ["Gumball drag", "Move / rotate / scale selection (F10 on)"],
    ],
  },
];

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
  const [section, setSection] = useState<SectionId>(() => normalizeSection(initialSection));
  const [collapsed, setCollapsed] = useState<Record<string, boolean>>({});
  const [modePreview, setModePreview] = useState("rendered");
  const [newAlias, setNewAlias] = useState("");
  const [newMacro, setNewMacro] = useState("");
  const [feedback, setFeedback] = useState<string | null>(null);
  const fileRef = useRef<HTMLInputElement | null>(null);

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
  const patchFreecad = (freecad: Partial<RhinoOptionsState["freecad"]>) =>
    patch({ ...options, freecad: { ...options.freecad, ...freecad } });

  const applySunPreset = (elevation: number, azimuth: number) =>
    patchRender({ sunElevationDeg: elevation, sunAzimuthDeg: azimuth });

  const handleOk = () => {
    saveRhinoOptions(options);
    setFeedback("Options saved.");
    onClose();
  };

  const handleExport = () => {
    const blob = new Blob([JSON.stringify(options, null, 2)], { type: "application/json" });
    const url = URL.createObjectURL(blob);
    const a = document.createElement("a");
    a.href = url;
    a.download = "openrhino-rhino-options.json";
    document.body.appendChild(a);
    a.click();
    a.remove();
    window.setTimeout(() => URL.revokeObjectURL(url), 1000);
    setFeedback("Exported openrhino-rhino-options.json");
  };

  const handleImportFile = (file: File | undefined) => {
    if (!file) return;
    void file.text().then((text) => {
      try {
        const merged = mergeOptionsFile(JSON.parse(text) as unknown);
        if (!merged) {
          setFeedback("Import failed: file is not a Rhino options JSON object.");
          return;
        }
        patch(merged);
        saveRhinoOptions(merged);
        setFeedback(`Imported options from ${file.name}.`);
      } catch {
        setFeedback("Import failed: could not parse JSON file.");
      }
    });
  };

  const addAlias = () => {
    const alias = newAlias.trim();
    const macro = newMacro.trim();
    if (!alias || !macro) {
      setFeedback("Enter both an alias and its macro / command.");
      return;
    }
    patch({ ...options, customAliases: { ...options.customAliases, [alias]: macro } });
    setNewAlias("");
    setNewMacro("");
    setFeedback(`Alias "${alias}" added.`);
  };

  const deleteAlias = (alias: string) => {
    const nextAliases = { ...options.customAliases };
    delete nextAliases[alias];
    patch({ ...options, customAliases: nextAliases });
  };

  const aliasEntries = Object.entries(options.customAliases);

  /* ----------------------------- panes ----------------------------- */

  const paneUnits = (
    <>
      <div style={S.card}>
        <div style={S.cardTitle}>Document Units</div>
        <Row label="Unit system">
          <select
            value={options.units}
            onChange={(e) => setUnits(e.target.value as RhinoUnitSystem)}
            style={S.select}
            aria-label="Unit system"
          >
            <option value="mm">Millimeters (mm)</option>
            <option value="cm">Centimeters (cm)</option>
            <option value="m">Meters (m)</option>
            <option value="ft">Feet (ft)</option>
            <option value="in">Inches (in)</option>
          </select>
        </Row>
        <Row label="Display precision">
          <select
            value={options.displayPrecision}
            onChange={(e) => setPrecision(Number(e.target.value))}
            style={S.select}
            aria-label="Display precision"
          >
            {[0, 1, 2, 3, 4].map((n) => (
              <option key={n} value={n}>{n} decimal{n === 1 ? "" : "s"}</option>
            ))}
          </select>
        </Row>
        <p style={S.hint}>
          Model geometry is stored in metres; the Arch Inspector converts dimensions, areas
          (suffix²) and volumes (suffix³) into this display unit automatically.
        </p>
      </div>
    </>
  );

  const paneGrid = (
    <>
      <div style={S.card}>
        <div style={S.cardTitle}>Construction Grid</div>
        <NumberRow label="Grid count (divisions)" value={options.grid.count} min={10} max={400} step={10}
          onChange={(v) => patchGrid({ count: Math.round(v) })} />
        <NumberRow label="Minor spacing" value={options.grid.minorSpacing} min={0.05} step={0.1}
          onChange={(v) => patchGrid({ minorSpacing: v })} />
        <NumberRow label="Major line every N" value={options.grid.majorEvery} min={1} max={50} step={1}
          onChange={(v) => patchGrid({ majorEvery: Math.max(1, Math.round(v)) })} />
        <Row label="Show grid">
          <Toggle label="Show grid" checked={options.grid.showGrid} onChange={(v) => patchGrid({ showGrid: v })} />
        </Row>
        <Row label="Show axes">
          <Toggle label="Show axes" checked={options.grid.showAxes} onChange={(v) => patchGrid({ showAxes: v })} />
        </Row>
        <p style={S.hint}>Grid spacing, extent and visibility update the viewport live.</p>
      </div>
    </>
  );

  const paneRender = (
    <>
      <div style={S.card}>
        <div style={S.cardTitle}>Sun Study — Directional Light</div>
        <SliderRow label="Sun Elevation" value={options.render.sunElevationDeg} min={5} max={85} step={1} unit="°"
          onChange={(v) => patchRender({ sunElevationDeg: v })} />
        <SliderRow label="Sun Azimuth" value={options.render.sunAzimuthDeg} min={0} max={360} step={1} unit="°"
          onChange={(v) => patchRender({ sunAzimuthDeg: v })} />
        <Row label="Time of day">
          <span style={{ display: "inline-flex", gap: "6px", flexWrap: "wrap" }}>
            <button type="button" style={S.btn} onClick={() => applySunPreset(18, 95)}>
              <Clock size={13} /> Morning 08:30
            </button>
            <button type="button" style={S.btn} onClick={() => applySunPreset(68, 180)}>
              <Clock size={13} /> Noon 12:00
            </button>
            <button type="button" style={S.btn} onClick={() => applySunPreset(12, 265)}>
              <Clock size={13} /> Golden Hour 16:30
            </button>
          </span>
        </Row>
      </div>
      <div style={S.card}>
        <div style={S.cardTitle}>Rendered View</div>
        <SliderRow label="Sun Intensity" value={options.render.sunIntensity} min={0} max={4} step={0.1}
          onChange={(v) => patchRender({ sunIntensity: v })} />
        <SliderRow label="Ambient Intensity" value={options.render.ambientIntensity} min={0} max={2} step={0.05}
          onChange={(v) => patchRender({ ambientIntensity: v })} />
        <SliderRow label="Exposure" value={options.render.exposure} min={0.2} max={2.5} step={0.05}
          onChange={(v) => patchRender({ exposure: v })} />
        <Row label="Shadows">
          <Toggle label="Shadows" checked={options.render.shadowsEnabled}
            onChange={(v) => patchRender({ shadowsEnabled: v })} />
        </Row>
        <Row label="Ground shadow catcher plane">
          <Toggle label="Ground shadow catcher" checked={options.render.groundShadowPlane}
            onChange={(v) => patchRender({ groundShadowPlane: v })} />
        </Row>
        <Row label="Environment style">
          <select value={options.render.envStyle}
            onChange={(e) => patchRender({ envStyle: e.target.value as RhinoOptionsState["render"]["envStyle"] })}
            style={S.select} aria-label="Environment style">
            <option value="studio">Studio</option>
            <option value="sky">Clear Sky</option>
            <option value="overcast">Overcast</option>
          </select>
        </Row>
      </div>
    </>
  );

  const paneLevels = (
    <div style={S.card}>
      <div style={S.cardTitle}>Building Levels (BIM)</div>
      <table style={{ width: "100%", borderCollapse: "collapse", fontSize: "13px" }}>
        <thead>
          <tr style={{ color: "#8fa0b5", textAlign: "left" }}>
            <th style={{ padding: "6px 8px", borderBottom: "1px solid #2b333f" }}>Level</th>
            <th style={{ padding: "6px 8px", borderBottom: "1px solid #2b333f" }}>Elevation</th>
            <th style={{ padding: "6px 8px", borderBottom: "1px solid #2b333f" }}>Story height</th>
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
      <p style={{ ...S.hint, marginTop: "10px" }}>
        Default architectural levels shipped with the document. Objects reference a level in the
        Arch Inspector (Identity Data → Level), and the Building Schedule groups areas by level.
      </p>
    </div>
  );

  const paneAppearance = (
    <div style={S.card}>
      <div style={S.cardTitle}>Appearance</div>
      <Row label="Theme">
        <select value={options.appearance.theme}
          onChange={(e) => patchAppearance({ theme: e.target.value as RhinoOptionsState["appearance"]["theme"] })}
          style={S.select} aria-label="Theme">
          <option value="rhino-dark">Rhino Dark</option>
          <option value="rhino-light">Studio Light</option>
        </select>
      </Row>
      <ColorRow label="Viewport background (top)" value={options.appearance.viewportBgTop}
        onChange={(v) => patchAppearance({ viewportBgTop: v })} />
      <ColorRow label="Viewport background (bottom)" value={options.appearance.viewportBgBottom}
        onChange={(v) => patchAppearance({ viewportBgBottom: v })} />
      <ColorRow label="Selection gold" value={options.appearance.selectionColor}
        onChange={(v) => patchAppearance({ selectionColor: v })} />
      <ColorRow label="Sub-object highlight" value={options.appearance.subObjectColor}
        onChange={(v) => patchAppearance({ subObjectColor: v })} />
      <ColorRow label="Accent color" value={options.appearance.accentColor}
        onChange={(v) => patchAppearance({ accentColor: v })} />
    </div>
  );

  const paneDisplay = (
    <>
      <div style={S.card}>
        <div style={S.cardTitle}>Display Mode Preview</div>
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
                <span style={{ display: "block", fontWeight: 600, fontSize: "12px" }}>{mode.label}</span>
                <span style={{ display: "block", color: "#7e8b9d", fontSize: "11px" }}>{mode.blurb}</span>
              </button>
            );
          })}
        </div>
        <p style={{ ...S.hint, marginTop: "8px" }}>
          The active viewport mode is switched from the viewport toolbar; the overrides below
          apply to rendered / arctic / technical / pen shading.
        </p>
      </div>
      <div style={S.card}>
        <div style={S.cardTitle}>Display Overrides</div>
        <Row label="Show edges">
          <Toggle label="Show edges" checked={options.displayOverrides.showEdges}
            onChange={(v) => patchOverrides({ showEdges: v })} />
        </Row>
        <Row label="Show isocurves">
          <Toggle label="Show isocurves" checked={options.displayOverrides.showIsocurves}
            onChange={(v) => patchOverrides({ showIsocurves: v })} />
        </Row>
        <SliderRow label="Edge opacity" value={options.displayOverrides.edgeOpacity} min={0} max={1} step={0.05}
          onChange={(v) => patchOverrides({ edgeOpacity: v })} />
        <SliderRow label="Arctic ambient strength" value={options.displayOverrides.arcticAmbientStrength}
          min={0} max={1.5} step={0.05} onChange={(v) => patchOverrides({ arcticAmbientStrength: v })} />
        <ColorRow label="Pen paper color" value={options.displayOverrides.penPaperColor}
          onChange={(v) => patchOverrides({ penPaperColor: v })} />
        <ColorRow label="Technical background" value={options.displayOverrides.technicalBgColor}
          onChange={(v) => patchOverrides({ technicalBgColor: v })} />
      </div>
    </>
  );

  const paneModeling = (
    <div style={S.card}>
      <div style={S.cardTitle}>Modeling Aids</div>
      <NumberRow label="Grid snap step" value={options.modelingAids.gridSnapStep} min={0.01} step={0.1}
        onChange={(v) => patchAids({ gridSnapStep: v })} />
      <Row label="Ortho snap angle">
        <select value={options.modelingAids.orthoAngleDeg}
          onChange={(e) => patchAids({ orthoAngleDeg: Number(e.target.value) })}
          style={S.select} aria-label="Ortho snap angle">
          {[15, 30, 45, 90].map((n) => (
            <option key={n} value={n}>{n}°</option>
          ))}
        </select>
      </Row>
      <SliderRow label="Osnap hit radius" value={options.modelingAids.osnapRadiusPx} min={8} max={24} step={1} unit="px"
        onChange={(v) => patchAids({ osnapRadiusPx: Math.round(v) })} />
      <SliderRow label="Gumball size" value={options.modelingAids.gumballSize} min={0.5} max={3} step={0.1}
        onChange={(v) => patchAids({ gumballSize: v })} digits={1} />
      <Row label="Default PushPull mode">
        <select value={options.modelingAids.pushPullMode}
          onChange={(e) => patchAids({ pushPullMode: e.target.value as RhinoOptionsState["modelingAids"]["pushPullMode"] })}
          style={S.select} aria-label="Default PushPull mode">
          <option value="extrude">Extrude (walls)</option>
          <option value="extend">Extend (move face)</option>
        </select>
      </Row>
      <p style={S.hint}>Ctrl+Shift+Click a face to sub-object select it, then drag the Gumball (or use the Arch Inspector) to PushPull.</p>
    </div>
  );

  const paneAliases = (
    <div style={S.card}>
      <div style={S.cardTitle}>Custom Aliases</div>
      {aliasEntries.length === 0 ? (
        <p style={S.hint}>No custom aliases yet. Add one below — e.g. <code>ZE → ZoomExtents</code>.</p>
      ) : (
        aliasEntries.map(([alias, macro]) => (
          <div key={alias} style={{ display: "flex", alignItems: "center", gap: "8px", padding: "5px 0", borderBottom: "1px solid #232b36" }}>
            <code style={{ width: "150px", color: "#ffd166", fontWeight: 700 }}>{alias}</code>
            <span style={{ flex: 1, color: "#c9d3e0" }}>{macro}</span>
            <button type="button" style={S.iconBtn} onClick={() => deleteAlias(alias)} aria-label={`Delete alias ${alias}`}>
              <X size={14} />
            </button>
          </div>
        ))
      )}
      <div style={{ display: "flex", gap: "8px", marginTop: "12px", flexWrap: "wrap" }}>
        <input value={newAlias} onChange={(e) => setNewAlias(e.target.value)}
          placeholder="Alias (e.g. ZE)" style={{ ...S.input, width: "150px" }} aria-label="New alias" spellCheck={false}
          onKeyDown={(e) => { if (e.key === "Enter") addAlias(); }} />
        <input value={newMacro} onChange={(e) => setNewMacro(e.target.value)}
          placeholder="Macro / Command (e.g. ZoomExtents)" style={{ ...S.input, flex: 1, minWidth: "180px" }}
          aria-label="Alias macro or command" spellCheck={false}
          onKeyDown={(e) => { if (e.key === "Enter") addAlias(); }} />
        <button type="button" style={S.btn} onClick={addAlias}>Add Alias</button>
      </div>
    </div>
  );

  const paneKeyboard = (
    <div style={S.card}>
      <div style={S.cardTitle}>Keyboard Shortcuts (Rhino Reference)</div>
      {KEYBOARD_GROUPS.map((group) => (
        <div key={group.title} style={{ marginBottom: "12px" }}>
          <div style={{ color: "#8fa0b5", fontWeight: 700, fontSize: "12px", marginBottom: "4px" }}>{group.title}</div>
          <table style={{ width: "100%", borderCollapse: "collapse" }}>
            <tbody>
              {group.rows.map(([key, desc]) => (
                <tr key={key}>
                  <td style={{ padding: "4px 8px 4px 0", width: "170px" }}>
                    <code style={{ background: "#0f141b", border: "1px solid #39434f", borderRadius: "5px", padding: "2px 7px", color: "#ffd166" }}>{key}</code>
                  </td>
                  <td style={{ padding: "4px 0", color: "#c9d3e0" }}>{desc}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      ))}
    </div>
  );

  const paneFreecad = (
    <div style={S.card}>
      <div style={S.cardTitle}>FreeCAD Bridge</div>
      <Row label="FreeCADCmd.exe path">
        <input value={options.freecad.customPath}
          onChange={(e) => patchFreecad({ customPath: e.target.value })}
          placeholder="C:\\Program Files\\FreeCAD 1.0\\bin\\FreeCADCmd.exe"
          style={{ ...S.input, width: "320px" }} spellCheck={false} aria-label="FreeCADCmd.exe path" />
      </Row>
      <Row label="Auto-sync on Blueprint compile">
        <Toggle label="Auto-sync on Blueprint compile" checked={options.freecad.autoSyncOnBuild}
          onChange={(v) => patchFreecad({ autoSyncOnBuild: v })} />
      </Row>
      <p style={S.hint}>
        Override path is used by the FreeCAD Live Bridge probe and sync. Leave empty to
        auto-detect FreeCADCmd.exe on PATH / standard install locations.
      </p>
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
    freecad: paneFreecad,
  };
  const activeItem = TREE.flatMap((g) => g.items).find((i) => i.id === section);

  return (
    <div style={S.overlay} onPointerDown={(e) => { if (e.target === e.currentTarget) onClose(); }}>
      <div style={S.dialog} role="dialog" aria-modal="true" aria-label="Rhino Options">
        <div style={S.header}>
          <div>
            <div style={{ fontSize: "16px", fontWeight: 700 }}>Options</div>
            <div style={{ color: "#7e8b9d", fontSize: "12px" }}>
              Document Properties · Rhino Options — {activeItem?.label ?? "Units"}
            </div>
          </div>
          <button type="button" style={S.iconBtn} onClick={onClose} aria-label="Close options">
            <X size={17} />
          </button>
        </div>

        <div style={S.body}>
          <nav style={S.tree} aria-label="Options sections">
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
                    {group.group}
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
                        {item.label}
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
          <button type="button" style={S.btn} onClick={() => { onResetDefaults(); setFeedback("Defaults restored."); }}>
            <RotateCcw size={14} /> Reset Defaults
          </button>
          <button type="button" style={S.btn} onClick={() => fileRef.current?.click()}>
            <Upload size={14} /> Import .json
          </button>
          <button type="button" style={S.btn} onClick={handleExport}>
            <Download size={14} /> Export .json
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
            <Check size={15} /> OK
          </button>
        </div>
      </div>
    </div>
  );
}
