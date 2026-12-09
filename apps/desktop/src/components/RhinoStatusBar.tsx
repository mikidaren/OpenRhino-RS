import type { CSSProperties, ReactNode } from "react";
import { Layers } from "lucide-react";
import type { GumballMode, ModelingAids, OsnapFilters } from "../types/blueprint";
import { t } from "../i18n/index";
import type { AppLanguage } from "../i18n/index";

export interface RhinoStatusBarProps {
  cursorPos: [number, number, number];
  activeLayer: string;
  aids: ModelingAids;
  selectedCount: number;
  totalObjects: number;
  lastCommand: string | null;
  isTauri: boolean;
  onToggleAid: (
    key:
      | "gridSnap"
      | "ortho"
      | "planar"
      | "osnap"
      | "smartTrack"
      | "gumball"
      | "showGrid"
      | "recordHistory",
  ) => void;
  onGumballModeChange: (mode: GumballMode) => void;
  onRunCommand: (cmd: string) => void;
  osnapFilters?: OsnapFilters;
  onToggleOsnapFilter?: (key: keyof OsnapFilters) => void;
  language?: AppLanguage;
}

function formatCoord(value: number): string {
  if (!Number.isFinite(value)) return "0.00";
  const rounded = value.toFixed(2);
  return rounded === "-0.00" ? "0.00" : rounded;
}

const DEFAULT_OSNAP_FILTERS: OsnapFilters = { end: true, mid: true, cen: true, grid: true };

const OSNAP_FIELDS: { key: keyof OsnapFilters; labelKey: string; fallbackLabel: string; titleKey: string; fallbackTitle: string }[] = [
  { key: "end", labelKey: "status.osnapEnd", fallbackLabel: "End", titleKey: "status.osnapEndTitle", fallbackTitle: "Snap to curve endpoints" },
  { key: "mid", labelKey: "status.osnapMid", fallbackLabel: "Mid", titleKey: "status.osnapMidTitle", fallbackTitle: "Snap to curve midpoints" },
  { key: "cen", labelKey: "status.osnapCen", fallbackLabel: "Cen", titleKey: "status.osnapCenTitle", fallbackTitle: "Snap to centers (circle, arc, sphere)" },
  { key: "grid", labelKey: "status.osnapGrid", fallbackLabel: "Grid", titleKey: "status.osnapGridTitle", fallbackTitle: "Snap to grid points" },
];

function CoordBox({ label, value, colorClass, language = "en" }: { label: string; value: number; colorClass: string; language?: AppLanguage }) {
  return (
    <span className="rhino-coord-box" title={`${t(language, "status.cplane", "CPlane")} ${label}: ${formatCoord(value)} mm`}>
      <span className={`rhino-coord-box__label ${colorClass}`}>{label}</span>
      <span className="rhino-coord-box__value">{formatCoord(value)}</span>
    </span>
  );
}

export default function RhinoStatusBar({
  cursorPos,
  activeLayer,
  aids,
  selectedCount,
  totalObjects,
  lastCommand,
  isTauri,
  onToggleAid,
  onGumballModeChange,
  onRunCommand,
  osnapFilters,
  onToggleOsnapFilter,
  language,
}: RhinoStatusBarProps) {
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const tr = (key: string, fallback?: string): string => t(lang, key, fallback);

  const filters: OsnapFilters = osnapFilters ?? aids.osnapFilters ?? DEFAULT_OSNAP_FILTERS;

  const aidToggles: {
    key: RhinoStatusBarProps["onToggleAid"] extends (key: infer K) => void ? K : never;
    label: string;
    active: boolean;
    title: string;
    suffix?: ReactNode;
  }[] = [
    {
      key: "gridSnap",
      label: tr("status.gridSnap", "Grid Snap"),
      active: aids.gridSnap,
      title: `${tr("status.gridSnapTitle", "Toggle grid snap")}${aids.gridSnap ? ` (${tr("status.gridSnapStep", "step")} ${aids.gridSnapStep} mm)` : ""}`,
      suffix: aids.gridSnap ? (
        <span className="rhino-aid-toggle__suffix"> {aids.gridSnapStep}</span>
      ) : null,
    },
    { key: "ortho", label: tr("status.ortho", "Ortho"), active: aids.ortho, title: tr("status.orthoTitle", "Toggle Ortho (F8)") },
    { key: "planar", label: tr("status.planar", "Planar"), active: aids.planar, title: tr("status.planarTitle", "Toggle Planar mode") },
    { key: "osnap", label: tr("status.osnap", "Osnap"), active: aids.osnap, title: tr("status.osnapTitle", "Toggle object snaps (F3)") },
    {
      key: "smartTrack",
      label: tr("status.smartTrack", "SmartTrack"),
      active: aids.smartTrack,
      title: tr("status.smartTrackTitle", "Toggle SmartTrack"),
    },
    { key: "showGrid", label: tr("status.grid", "Grid"), active: aids.showGrid, title: tr("status.gridTitle", "Toggle grid display (F7)") },
    {
      key: "recordHistory",
      label: tr("status.recordHistory", "Record History"),
      active: aids.recordHistory,
      title: tr("status.recordHistoryTitle", "Record command history for editing"),
    },
  ];

  const gumballModes: { mode: GumballMode; pill: string; label: string }[] = [
    { mode: "translate", pill: "M", label: tr("status.gumballMove", "Gumball Move") },
    { mode: "rotate", pill: "R", label: tr("status.gumballRotate", "Gumball Rotate") },
    { mode: "scale", pill: "S", label: tr("status.gumballScale", "Gumball Scale") },
  ];

  const aidBtn = (toggle: (typeof aidToggles)[number]) => (
    <button
      key={toggle.key}
      type="button"
      className={`rhino-aid-toggle${toggle.active ? " is-active" : ""}`}
      aria-pressed={toggle.active}
      title={toggle.title}
      onClick={() => onToggleAid(toggle.key)}
    >
      {toggle.label}
      {toggle.suffix}
    </button>
  );

  const osnapStyle: CSSProperties = aids.osnap ? {} : { opacity: 0.5 };

  return (
    <div className="rhino-status-bar" aria-label={tr("status.aria", "Rhino status bar")}>
      {/* CPlane cursor coordinates */}
      <span className="rhino-status-bar__coords">
        <CoordBox label="X" value={cursorPos[0]} colorClass="rhino-coord-box__label--x" language={lang} />
        <CoordBox label="Y" value={cursorPos[1]} colorClass="rhino-coord-box__label--y" language={lang} />
        <CoordBox label="Z" value={cursorPos[2]} colorClass="rhino-coord-box__label--z" language={lang} />
      </span>

      <span className="rhino-status-bar__divider" />

      {/* Active layer */}
      <span className="rhino-layer-pill" title={`${tr("status.activeLayer", "Active layer")}: ${activeLayer}`}>
        <Layers size={12} className="rhino-layer-pill__icon" />
        <span className="rhino-layer-pill__name">{activeLayer}</span>
      </span>

      {/* Selection */}
      <span
        className="rhino-status-bar__selection"
        title={`${selectedCount} ${tr("status.of", "of")} ${totalObjects} ${tr("status.objectsSuffix", "objects")}`}
      >
        <strong
          className={`rhino-status-bar__selection-count${selectedCount > 0 ? " is-active" : ""}`}
        >
          {selectedCount} {tr("status.selectedSuffix", "selected")}
        </strong>
        <span className="rhino-status-bar__selection-total"> / {totalObjects} {tr("status.objectsSuffix", "objects")}</span>
      </span>

      <span className="rhino-status-bar__divider" />

      {/* Modeling aids: Grid Snap / Ortho / Planar / Osnap ... */}
      {aidToggles.slice(0, 4).map(aidBtn)}

      {/* Rhino 8/9 inline Osnap filter checkboxes: End / Mid / Cen / Grid */}
      <span
        role="group"
        aria-label={tr("status.osnapFiltersAria", "Osnap filters")}
        style={{ display: "inline-flex", alignItems: "center", gap: 1, ...osnapStyle }}
      >
        {OSNAP_FIELDS.map(({ key, labelKey, fallbackLabel, titleKey, fallbackTitle }) => {
          const active = filters[key];
          return (
            <button
              key={key}
              type="button"
              className={`rhino-aid-toggle rhino-osnap-toggle${active && aids.osnap ? " is-active" : ""}`}
              aria-pressed={active}
              title={`${tr(titleKey, fallbackTitle)} (${aids.osnap && active ? tr("status.on", "on") : tr("status.off", "off")})`}
              onClick={() => onToggleOsnapFilter?.(key)}
              style={{
                padding: "2px 6px",
                fontSize: 10.5,
                display: "inline-flex",
                alignItems: "center",
                gap: 4,
              }}
            >
              <span
                aria-hidden="true"
                style={{
                  width: 9,
                  height: 9,
                  borderRadius: 2,
                  border: "1px solid var(--line-strong)",
                  background: active && aids.osnap ? "var(--accent)" : "transparent",
                  boxShadow: active && aids.osnap ? "inset 0 0 0 1.5px #0d1520" : "none",
                  flex: "none",
                }}
              />
              {tr(labelKey, fallbackLabel)}
            </button>
          );
        })}
      </span>

      {aidBtn(aidToggles[4] as (typeof aidToggles)[number])}

      {/* Gumball + M/R/S mode pills */}
      <span
        className={`rhino-gumball-controls${aids.gumball ? " is-on" : " is-off"}`}
        style={{ display: "inline-flex", alignItems: "center", gap: 3 }}
      >
        <button
          type="button"
          className={`rhino-aid-toggle${aids.gumball ? " is-active" : ""}`}
          aria-pressed={aids.gumball}
          title={`${tr("status.gumballTitle", "Toggle Gumball widget (F10)")} — ${aids.gumball ? tr("status.on", "on") : tr("status.off", "off")}; ${tr("status.gumballModeHint", "M/R/S pick its mode")}`}
          onClick={() => onToggleAid("gumball")}
        >
          {tr("status.gumball", "Gumball")}
        </button>
        {gumballModes.map(({ mode, pill, label }) => {
          const active = aids.gumballMode === mode;
          return (
            <button
              key={mode}
              type="button"
              className={`rhino-gumball-pill${active ? " is-active" : ""}`}
              aria-pressed={active}
              title={`${label} (${pill})`}
              onClick={() => onGumballModeChange(mode)}
            >
              {pill}
            </button>
          );
        })}
      </span>

      {aidToggles.slice(5).map(aidBtn)}

      <span style={{ flex: 1, minWidth: 12 }} />

      {/* Units */}
      <span className="rhino-status-bar__units" title={tr("status.unitsTitle", "Model units: Millimeters")}>
        {tr("status.units", "Millimeters")}
      </span>

      <span className="rhino-status-bar__divider" />

      {/* Runtime */}
      <span
        className="rhino-status-bar__runtime"
        title={
          isTauri
            ? tr("status.runtimeTauriTitle", "Tauri desktop runtime — commands run in the Rust core")
            : tr("status.runtimeBrowserTitle", "Browser preview runtime — lightweight JS evaluator bridge")
        }
      >
        <span
          className={`rhino-status-bar__runtime-dot${isTauri ? " is-tauri" : " is-browser"}`}
        />
        {isTauri ? tr("status.runtimeTauri", "Tauri") : tr("status.runtimeBrowser", "Browser")}
      </span>

      <span className="rhino-status-bar__divider" />

      {/* Last command readout — click to repeat */}
      <button
        type="button"
        className="rhino-last-command"
        disabled={!lastCommand}
        title={lastCommand ? `${tr("status.repeatTitlePrefix", "Repeat")} ${lastCommand}` : tr("status.noCommand", "No command run yet")}
        onClick={() => {
          if (lastCommand) onRunCommand(lastCommand);
        }}
      >
        {tr("status.last", "Last:")} <span className="rhino-last-command__value">{lastCommand ?? "—"}</span>
      </button>
    </div>
  );
}
