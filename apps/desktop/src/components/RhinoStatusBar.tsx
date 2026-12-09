import type { CSSProperties, ReactNode } from "react";
import { Layers } from "lucide-react";
import type { GumballMode, ModelingAids, OsnapFilters } from "../types/blueprint";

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
}

function formatCoord(value: number): string {
  if (!Number.isFinite(value)) return "0.00";
  const rounded = value.toFixed(2);
  return rounded === "-0.00" ? "0.00" : rounded;
}

const DEFAULT_OSNAP_FILTERS: OsnapFilters = { end: true, mid: true, cen: true, grid: true };

const OSNAP_FIELDS: { key: keyof OsnapFilters; label: string; title: string }[] = [
  { key: "end", label: "End", title: "Snap to curve endpoints" },
  { key: "mid", label: "Mid", title: "Snap to curve midpoints" },
  { key: "cen", label: "Cen", title: "Snap to centers (circle, arc, sphere)" },
  { key: "grid", label: "Grid", title: "Snap to grid points" },
];

function CoordBox({ label, value, colorClass }: { label: string; value: number; colorClass: string }) {
  return (
    <span className="rhino-coord-box" title={`CPlane ${label}: ${formatCoord(value)} mm`}>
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
}: RhinoStatusBarProps) {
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
      label: "Grid Snap",
      active: aids.gridSnap,
      title: `Toggle grid snap${aids.gridSnap ? ` (step ${aids.gridSnapStep} mm)` : ""}`,
      suffix: aids.gridSnap ? (
        <span className="rhino-aid-toggle__suffix"> {aids.gridSnapStep}</span>
      ) : null,
    },
    { key: "ortho", label: "Ortho", active: aids.ortho, title: "Toggle Ortho (F8)" },
    { key: "planar", label: "Planar", active: aids.planar, title: "Toggle Planar mode" },
    { key: "osnap", label: "Osnap", active: aids.osnap, title: "Toggle object snaps (F3)" },
    {
      key: "smartTrack",
      label: "SmartTrack",
      active: aids.smartTrack,
      title: "Toggle SmartTrack",
    },
    { key: "showGrid", label: "Grid", active: aids.showGrid, title: "Toggle grid display (F7)" },
    {
      key: "recordHistory",
      label: "Record History",
      active: aids.recordHistory,
      title: "Record command history for editing",
    },
  ];

  const gumballModes: { mode: GumballMode; pill: string; label: string }[] = [
    { mode: "translate", pill: "M", label: "Gumball Move" },
    { mode: "rotate", pill: "R", label: "Gumball Rotate" },
    { mode: "scale", pill: "S", label: "Gumball Scale" },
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
    <div className="rhino-status-bar" aria-label="Rhino status bar">
      {/* CPlane cursor coordinates */}
      <span className="rhino-status-bar__coords">
        <CoordBox label="X" value={cursorPos[0]} colorClass="rhino-coord-box__label--x" />
        <CoordBox label="Y" value={cursorPos[1]} colorClass="rhino-coord-box__label--y" />
        <CoordBox label="Z" value={cursorPos[2]} colorClass="rhino-coord-box__label--z" />
      </span>

      <span className="rhino-status-bar__divider" />

      {/* Active layer */}
      <span className="rhino-layer-pill" title={`Active layer: ${activeLayer}`}>
        <Layers size={12} className="rhino-layer-pill__icon" />
        <span className="rhino-layer-pill__name">{activeLayer}</span>
      </span>

      {/* Selection */}
      <span
        className="rhino-status-bar__selection"
        title={`${selectedCount} of ${totalObjects} objects selected`}
      >
        <strong
          className={`rhino-status-bar__selection-count${selectedCount > 0 ? " is-active" : ""}`}
        >
          {selectedCount} selected
        </strong>
        <span className="rhino-status-bar__selection-total"> / {totalObjects} objects</span>
      </span>

      <span className="rhino-status-bar__divider" />

      {/* Modeling aids: Grid Snap / Ortho / Planar / Osnap ... */}
      {aidToggles.slice(0, 4).map(aidBtn)}

      {/* Rhino 8/9 inline Osnap filter checkboxes: End / Mid / Cen / Grid */}
      <span
        role="group"
        aria-label="Osnap filters"
        style={{ display: "inline-flex", alignItems: "center", gap: 1, ...osnapStyle }}
      >
        {OSNAP_FIELDS.map(({ key, label, title }) => {
          const active = filters[key];
          return (
            <button
              key={key}
              type="button"
              className={`rhino-aid-toggle rhino-osnap-toggle${active && aids.osnap ? " is-active" : ""}`}
              aria-pressed={active}
              title={`${title} (${aids.osnap && active ? "on" : "off"})`}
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
              {label}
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
          title={`Toggle Gumball widget (F10) — ${aids.gumball ? "on" : "off"}; M/R/S pick its mode`}
          onClick={() => onToggleAid("gumball")}
        >
          Gumball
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
      <span className="rhino-status-bar__units" title="Model units: Millimeters">
        Millimeters
      </span>

      <span className="rhino-status-bar__divider" />

      {/* Runtime */}
      <span
        className="rhino-status-bar__runtime"
        title={
          isTauri
            ? "Tauri desktop runtime — commands run in the Rust core"
            : "Browser preview runtime — lightweight JS evaluator bridge"
        }
      >
        <span
          className={`rhino-status-bar__runtime-dot${isTauri ? " is-tauri" : " is-browser"}`}
        />
        {isTauri ? "Tauri" : "Browser"}
      </span>

      <span className="rhino-status-bar__divider" />

      {/* Last command readout — click to repeat */}
      <button
        type="button"
        className="rhino-last-command"
        disabled={!lastCommand}
        title={lastCommand ? `Repeat ${lastCommand}` : "No command run yet"}
        onClick={() => {
          if (lastCommand) onRunCommand(lastCommand);
        }}
      >
        Last: <span className="rhino-last-command__value">{lastCommand ?? "—"}</span>
      </button>
    </div>
  );
}
