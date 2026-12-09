import type { CSSProperties, ReactNode } from "react";
import { Layers } from "lucide-react";
import type { GumballMode, ModelingAids } from "../types/blueprint";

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
}

function formatCoord(value: number): string {
  if (!Number.isFinite(value)) return "0.00";
  const rounded = value.toFixed(2);
  return rounded === "-0.00" ? "0.00" : rounded;
}

const barStyle: CSSProperties = {
  flex: "none",
  display: "flex",
  alignItems: "center",
  gap: 8,
  padding: "5px 10px",
  overflowX: "auto",
  whiteSpace: "nowrap",
  background: "linear-gradient(180deg, #171c23, #12161c)",
  borderTop: "1px solid #05070a",
  boxShadow: "0 -1px 0 rgba(255,255,255,0.04) inset",
  fontFamily: "var(--mono)",
  fontSize: 11,
  color: "var(--text-2)",
  zIndex: 15,
};

const dividerStyle: CSSProperties = {
  flex: "none",
  width: 1,
  height: 18,
  background: "var(--line)",
};

function CoordBox({ label, value, color }: { label: string; value: number; color: string }) {
  return (
    <span
      title={`CPlane ${label}: ${formatCoord(value)} mm`}
      style={{ display: "inline-flex", alignItems: "baseline", gap: 4 }}
    >
      <span style={{ color, fontWeight: 800 }}>{label}</span>
      <span
        style={{
          minWidth: 58,
          padding: "2px 6px",
          borderRadius: 4,
          border: "1px solid var(--line)",
          background: "#0d1117",
          color: "var(--text-0)",
          textAlign: "right",
        }}
      >
        {formatCoord(value)}
      </span>
    </span>
  );
}

function toggleStyle(active: boolean, boldWhenActive = true): CSSProperties {
  return {
    padding: "3px 8px",
    borderRadius: 5,
    border: "1px solid",
    borderColor: active ? "var(--accent-soft)" : "transparent",
    background: active ? "#1d2f45" : "transparent",
    color: active ? "#bfe3ff" : "var(--text-2)",
    fontFamily: "var(--mono)",
    fontSize: 11,
    fontWeight: active && boldWhenActive ? 800 : 600,
  };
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
}: RhinoStatusBarProps) {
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
        <span style={{ color: "var(--text-3)", fontWeight: 400 }}> {aids.gridSnapStep}</span>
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

  return (
    <div style={barStyle} aria-label="Rhino status bar">
      {/* CPlane cursor coordinates */}
      <span style={{ display: "inline-flex", alignItems: "center", gap: 5 }}>
        <CoordBox label="X" value={cursorPos[0]} color="#ff7b72" />
        <CoordBox label="Y" value={cursorPos[1]} color="#7ee787" />
        <CoordBox label="Z" value={cursorPos[2]} color="#79b8ff" />
      </span>

      <span style={dividerStyle} />

      {/* Active layer */}
      <span
        title={`Active layer: ${activeLayer}`}
        style={{
          display: "inline-flex",
          alignItems: "center",
          gap: 5,
          padding: "3px 9px",
          borderRadius: 999,
          border: "1px solid var(--line-strong)",
          background: "#0d1117",
          color: "var(--text-1)",
          maxWidth: 200,
        }}
      >
        <Layers size={12} style={{ color: "var(--amber)", flex: "none" }} />
        <span
          style={{
            overflow: "hidden",
            textOverflow: "ellipsis",
            fontWeight: 700,
          }}
        >
          {activeLayer}
        </span>
      </span>

      {/* Selection */}
      <span title={`${selectedCount} of ${totalObjects} objects selected`}>
        <strong style={{ color: selectedCount > 0 ? "var(--amber)" : "var(--text-1)" }}>
          {selectedCount} selected
        </strong>
        <span style={{ color: "var(--text-3)" }}> / {totalObjects} objects</span>
      </span>

      <span style={dividerStyle} />

      {/* Modeling aids */}
      {aidToggles.slice(0, 5).map((toggle) => (
        <button
          key={toggle.key}
          type="button"
          aria-pressed={toggle.active}
          title={toggle.title}
          onClick={() => onToggleAid(toggle.key)}
          style={toggleStyle(toggle.active)}
        >
          {toggle.label}
          {toggle.suffix}
        </button>
      ))}

      {/* Gumball + M/R/S mode pills */}
      <span style={{ display: "inline-flex", alignItems: "center", gap: 3 }}>
        <button
          type="button"
          aria-pressed={aids.gumball}
          title={`Toggle Gumball widget (F10) — ${aids.gumball ? "on" : "off"}; M/R/S pick its mode`}
          onClick={() => onToggleAid("gumball")}
          style={toggleStyle(aids.gumball)}
        >
          Gumball
        </button>
        {gumballModes.map(({ mode, pill, label }) => {
          const active = aids.gumballMode === mode;
          return (
            <button
              key={mode}
              type="button"
              aria-pressed={active}
              title={`${label} (${pill})`}
              onClick={() => onGumballModeChange(mode)}
              style={{
                width: 20,
                padding: "3px 0",
                textAlign: "center",
                borderRadius: 5,
                border: "1px solid",
                borderColor: active ? "var(--accent-soft)" : "var(--line)",
                background: active ? "var(--accent-soft)" : "#0d1117",
                color: active ? "#fff" : "var(--text-3)",
                fontFamily: "var(--mono)",
                fontSize: 10.5,
                fontWeight: 800,
                opacity: aids.gumball ? 1 : 0.55,
              }}
            >
              {pill}
            </button>
          );
        })}
      </span>

      {aidToggles.slice(5).map((toggle) => (
        <button
          key={toggle.key}
          type="button"
          aria-pressed={toggle.active}
          title={toggle.title}
          onClick={() => onToggleAid(toggle.key)}
          style={toggleStyle(toggle.active)}
        >
          {toggle.label}
          {toggle.suffix}
        </button>
      ))}

      <span style={{ flex: 1, minWidth: 12 }} />

      {/* Units */}
      <span
        title="Model units: Millimeters"
        style={{ color: "var(--text-2)", fontWeight: 600 }}
      >
        Millimeters
      </span>

      <span style={dividerStyle} />

      {/* Runtime */}
      <span
        title={
          isTauri
            ? "Tauri desktop runtime — commands run in the Rust core"
            : "Browser preview runtime — lightweight JS evaluator bridge"
        }
        style={{ display: "inline-flex", alignItems: "center", gap: 5 }}
      >
        <span
          style={{
            width: 8,
            height: 8,
            borderRadius: "50%",
            background: isTauri ? "var(--green)" : "var(--amber)",
            boxShadow: `0 0 7px ${isTauri ? "rgba(88,196,114,0.8)" : "rgba(240,185,60,0.8)"}`,
          }}
        />
        {isTauri ? "Tauri" : "Browser"}
      </span>

      <span style={dividerStyle} />

      {/* Last command readout — click to repeat */}
      <button
        type="button"
        disabled={!lastCommand}
        title={lastCommand ? `Repeat ${lastCommand}` : "No command run yet"}
        onClick={() => {
          if (lastCommand) onRunCommand(lastCommand);
        }}
        style={{
          padding: "3px 8px",
          borderRadius: 5,
          border: "1px solid transparent",
          background: "transparent",
          color: lastCommand ? "var(--text-1)" : "var(--text-3)",
          fontFamily: "var(--mono)",
          fontSize: 11,
          maxWidth: 280,
          overflow: "hidden",
          textOverflow: "ellipsis",
        }}
      >
        Last: <span style={{ color: "var(--amber)", fontWeight: 700 }}>{lastCommand ?? "—"}</span>
      </button>
    </div>
  );
}
