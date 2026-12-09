import type { CSSProperties } from "react";
import {
  Axis3d,
  Ban,
  Box,
  Bug,
  Camera,
  Circle,
  CircleDot,
  Command,
  Cone,
  Contrast,
  Copy,
  Cylinder,
  Disc,
  Dna,
  Donut,
  Download,
  DraftingCompass,
  Eye,
  EyeOff,
  FlipHorizontal2,
  Ghost,
  Hammer,
  Hexagon,
  History,
  Info,
  Keyboard,
  Layers,
  LayoutDashboard,
  LayoutGrid,
  LifeBuoy,
  Link,
  Lock,
  LockOpen,
  Magnet,
  Maximize,
  Minus,
  Monitor,
  MousePointer2,
  Move,
  Orbit,
  Pentagon,
  PenTool,
  Plus,
  Pyramid,
  RectangleHorizontal,
  Redo2,
  RefreshCw,
  Rotate3d,
  RotateCw,
  Ruler,
  Scaling,
  Scan,
  Scissors,
  Shell,
  Shuffle,
  SquareDashed,
  Spline,
  Torus,
  Trash2,
  Undo2,
  Upload,
  Waypoints,
  Zap,
  ZoomIn,
} from "lucide-react";
import type { LucideIcon } from "lucide-react";
import type { DisplayMode, ViewportLayout } from "../types/blueprint";
import { findCommandSpec } from "../rhino/commands";

export type RibbonTabId =
  | "Standard"
  | "Curve"
  | "Solid"
  | "Transform"
  | "Display"
  | "FreeCAD"
  | "Blueprint";

export interface RhinoTopToolbarProps {
  activeTab: RibbonTabId;
  onTabChange: (tab: RibbonTabId) => void;
  displayMode: DisplayMode;
  viewportLayout: ViewportLayout;
  gumballEnabled: boolean;
  onRunCommand: (cmd: string) => void;
  onOpenFreeCad: () => void;
  onOpenShortcuts: () => void;
}

export interface RhinoLeftSidebarProps {
  activeCommand: string | null;
  onRunCommand: (cmd: string) => void;
}

function iconForCommand(name: string): LucideIcon {
  switch (name) {
    case "Line":
      return Minus;
    case "Polyline":
      return Waypoints;
    case "Circle":
    case "Sphere":
      return Circle;
    case "Arc":
      return DraftingCompass;
    case "Rectangle":
      return RectangleHorizontal;
    case "Polygon":
      return Pentagon;
    case "Helix":
      return Dna;
    case "InterpCrv":
      return PenTool;
    case "Box":
      return Box;
    case "Cylinder":
      return Cylinder;
    case "Cone":
      return Cone;
    case "Torus":
      return Torus;
    case "Plane":
      return SquareDashed;
    case "ExtrudeCrv":
      return Box;
    case "Revolve":
      return RefreshCw;
    case "Loft":
      return Layers;
    case "Pipe":
      return Donut;
    case "TwistTower":
      return Shell;
    case "Pavilion":
      return Pyramid;
    case "Flange":
      return Disc;
    case "Move":
      return Move;
    case "Copy":
      return Copy;
    case "Rotate":
      return RotateCw;
    case "Scale":
    case "Scale1D":
      return Scaling;
    case "Mirror":
      return FlipHorizontal2;
    case "Twist":
      return Rotate3d;
    case "ArrayLinear":
      return LayoutGrid;
    case "ArrayPolar":
      return Orbit;
    case "Join":
      return Link;
    case "Delete":
      return Trash2;
    case "Undo":
      return Undo2;
    case "Redo":
      return Redo2;
    case "BooleanUnion":
      return Plus;
    case "BooleanDifference":
      return Scissors;
    case "BooleanIntersection":
      return CircleDot;
    case "SyncFreeCAD":
      return RefreshCw;
    case "Import":
      return Download;
    case "ExportSTEP":
    case "ExportIGES":
    case "ExportOBJ":
    case "ExportSTL":
      return Upload;
    case "SelAll":
      return MousePointer2;
    case "SelNone":
      return Ban;
    case "SelLast":
      return History;
    case "Invert":
      return Shuffle;
    case "Hide":
      return EyeOff;
    case "Show":
      return Eye;
    case "Isolate":
      return Scan;
    case "Lock":
      return Lock;
    case "Unlock":
      return LockOpen;
    case "What":
      return Info;
    case "Distance":
      return Ruler;
    case "BoundingBox":
      return SquareDashed;
    case "Volume":
      return Box;
    case "Area":
      return LayoutGrid;
    case "Help":
      return LifeBuoy;
    case "ZoomExtents":
      return Maximize;
    case "ZoomSelected":
      return ZoomIn;
    case "4View":
      return LayoutDashboard;
    case "Top":
    case "Front":
    case "Right":
      return Monitor;
    case "Perspective":
      return Orbit;
    case "Shaded":
      return Contrast;
    case "Wireframe":
      return Hexagon;
    case "Ghosted":
      return Ghost;
    case "XRay":
      return Zap;
    case "Rendered":
      return Camera;
    case "Grid":
      return LayoutGrid;
    case "Ortho":
      return Plus;
    case "Osnap":
      return Magnet;
    case "Gumball":
      return Axis3d;
    case "Build":
      return Hammer;
    case "Grasshopper":
      return Bug;
    default:
      return Command;
  }
}

function tooltipFor(name: string): string {
  const spec = findCommandSpec(name);
  if (!spec) return name;
  const aliasHint = spec.aliases.length > 0 ? ` [${spec.aliases.join("] [")}]` : "";
  const shortcutHint = spec.shortcut ? ` (${spec.shortcut})` : "";
  return `${spec.name}${aliasHint}${shortcutHint} — ${spec.summary}`;
}

interface RibbonGroup {
  label: string;
  commands: string[];
}

const RIBBON_TABS: { id: RibbonTabId; icon: LucideIcon }[] = [
  { id: "Standard", icon: Command },
  { id: "Curve", icon: Spline },
  { id: "Solid", icon: Box },
  { id: "Transform", icon: Move },
  { id: "Display", icon: Eye },
  { id: "FreeCAD", icon: SquareDashed },
  { id: "Blueprint", icon: DraftingCompass },
];

const RIBBON_GROUPS: Record<RibbonTabId, RibbonGroup[]> = {
  Standard: [
    { label: "Create", commands: ["Box", "Cylinder", "Sphere", "Cone", "Torus", "Plane"] },
    { label: "Curve", commands: ["Line", "Polyline", "Circle", "Arc", "Rectangle", "Polygon"] },
    { label: "Select", commands: ["SelAll", "SelNone", "SelLast", "Invert"] },
    { label: "Edit", commands: ["Undo", "Redo", "Delete", "Join"] },
    { label: "Analyze", commands: ["What", "Distance", "BoundingBox", "Volume", "Area", "Help"] },
  ],
  Curve: [
    { label: "Draw", commands: ["Line", "Polyline", "Circle", "Arc", "Rectangle", "Polygon"] },
    { label: "Draw More", commands: ["Helix", "InterpCrv"] },
    { label: "Solid From Curve", commands: ["ExtrudeCrv", "Pipe", "Revolve", "Loft"] },
  ],
  Solid: [
    {
      label: "Primitives",
      commands: ["Box", "Cylinder", "Sphere", "Cone", "Torus", "Plane"],
    },
    {
      label: "Build",
      commands: ["ExtrudeCrv", "Revolve", "Loft", "Pipe", "TwistTower", "Pavilion", "Flange"],
    },
    { label: "Boolean", commands: ["BooleanUnion", "BooleanDifference", "BooleanIntersection"] },
  ],
  Transform: [
    { label: "Transform", commands: ["Move", "Copy", "Rotate", "Scale", "Scale1D", "Mirror", "Twist"] },
    { label: "Array", commands: ["ArrayLinear", "ArrayPolar"] },
    { label: "Edit", commands: ["Join", "Delete", "Undo", "Redo"] },
  ],
  Display: [
    {
      label: "View",
      commands: ["ZoomExtents", "ZoomSelected", "4View", "Top", "Front", "Right", "Perspective"],
    },
    { label: "Display Mode", commands: ["Shaded", "Wireframe", "Ghosted", "XRay", "Rendered"] },
    { label: "Aids", commands: ["Grid", "Ortho", "Osnap", "Gumball"] },
  ],
  FreeCAD: [
    {
      label: "FreeCAD Bridge",
      commands: ["SyncFreeCAD", "Import", "ExportSTEP", "ExportIGES", "ExportOBJ", "ExportSTL"],
    },
    { label: "Exact Boolean", commands: ["BooleanUnion", "BooleanDifference", "BooleanIntersection"] },
  ],
  Blueprint: [
    { label: "Graph", commands: ["Build", "Grasshopper", "SyncFreeCAD", "ExportSTEP"] },
    { label: "Generators", commands: ["TwistTower", "Pavilion", "Flange"] },
    { label: "Analyze", commands: ["What", "Distance", "BoundingBox", "Volume", "Area"] },
  ],
};

const DISPLAY_MODES: { mode: DisplayMode; command: string; icon: LucideIcon }[] = [
  { mode: "shaded", command: "Shaded", icon: Contrast },
  { mode: "wireframe", command: "Wireframe", icon: Hexagon },
  { mode: "ghosted", command: "Ghosted", icon: Ghost },
  { mode: "xray", command: "XRay", icon: Zap },
  { mode: "rendered", command: "Rendered", icon: Camera },
];

const ribbonCommandBtnStyle: CSSProperties = {
  display: "flex",
  flexDirection: "column",
  alignItems: "center",
  justifyContent: "center",
  gap: 3,
  minWidth: 52,
  padding: "5px 4px 4px",
  borderRadius: 7,
  border: "1px solid transparent",
  background: "transparent",
  color: "var(--text-1)",
};

function RibbonCommandButton({
  name,
  onRunCommand,
}: {
  name: string;
  onRunCommand: (cmd: string) => void;
}) {
  const spec = findCommandSpec(name);
  const canonical = spec?.name ?? name;
  const Icon = iconForCommand(canonical);
  return (
    <button
      type="button"
      title={tooltipFor(name)}
      onClick={() => onRunCommand(canonical)}
      style={ribbonCommandBtnStyle}
      onMouseEnter={(e) => {
        e.currentTarget.style.background = "#27384c";
        e.currentTarget.style.borderColor = "var(--accent-soft)";
        e.currentTarget.style.color = "#bfe3ff";
      }}
      onMouseLeave={(e) => {
        e.currentTarget.style.background = "transparent";
        e.currentTarget.style.borderColor = "transparent";
        e.currentTarget.style.color = "var(--text-1)";
      }}
    >
      <Icon size={18} />
      <span
        style={{
          fontSize: 9.5,
          lineHeight: 1.1,
          maxWidth: 64,
          overflow: "hidden",
          textOverflow: "ellipsis",
          whiteSpace: "nowrap",
        }}
      >
        {canonical}
      </span>
    </button>
  );
}

export function RhinoTopToolbar(props: RhinoTopToolbarProps): JSX.Element {
  const {
    activeTab,
    onTabChange,
    displayMode,
    viewportLayout,
    gumballEnabled,
    onRunCommand,
    onOpenFreeCad,
    onOpenShortcuts,
  } = props;

  const segBtn = (active: boolean): CSSProperties => ({
    display: "inline-flex",
    alignItems: "center",
    gap: 4,
    padding: "4px 8px",
    borderRadius: 6,
    border: "none",
    background: active ? "var(--accent-soft)" : "transparent",
    color: active ? "#fff" : "var(--text-2)",
    fontSize: 11,
    fontWeight: active ? 700 : 600,
    whiteSpace: "nowrap",
  });

  return (
    <div
      style={{
        flex: "none",
        background: "linear-gradient(180deg, #1d232d, #161b21)",
        borderBottom: "1px solid #05070a",
        zIndex: 15,
      }}
    >
      {/* Tab strip */}
      <div
        role="tablist"
        aria-label="Rhino ribbon tabs"
        style={{
          display: "flex",
          alignItems: "center",
          gap: 2,
          padding: "5px 10px 0",
          overflowX: "auto",
        }}
      >
        {RIBBON_TABS.map(({ id, icon: Icon }) => {
          const active = id === activeTab;
          return (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={active}
              title={`${id} tab`}
              onClick={() => onTabChange(id)}
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: 5,
                padding: "5px 11px",
                borderRadius: "7px 7px 0 0",
                border: "1px solid",
                borderBottom: "none",
                borderColor: active ? "var(--line-strong)" : "transparent",
                background: active ? "#232b36" : "transparent",
                color: active ? "#bfe3ff" : "var(--text-2)",
                fontSize: 11.5,
                fontWeight: 700,
                whiteSpace: "nowrap",
              }}
            >
              <Icon size={13} />
              {id}
            </button>
          );
        })}
        <span style={{ flex: 1 }} />
        <button
          type="button"
          title="Open the FreeCAD Live Bridge"
          onClick={onOpenFreeCad}
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 6,
            padding: "5px 10px",
            marginBottom: 4,
            borderRadius: 7,
            border: "1px solid #7a3410",
            background: "linear-gradient(180deg, #d96a2c, #a84a18)",
            color: "#fff",
            fontSize: 11.5,
            fontWeight: 700,
            whiteSpace: "nowrap",
          }}
        >
          <SquareDashed size={13} />
          FreeCAD Bridge
        </button>
        <button
          type="button"
          title="Keyboard shortcuts cheat sheet"
          onClick={onOpenShortcuts}
          style={{
            display: "inline-flex",
            alignItems: "center",
            gap: 6,
            padding: "5px 10px",
            marginBottom: 4,
            borderRadius: 7,
            border: "1px solid var(--line-strong)",
            background: "linear-gradient(180deg, #2b333f, #20262f)",
            color: "var(--text-0)",
            fontSize: 11.5,
            fontWeight: 600,
            whiteSpace: "nowrap",
          }}
        >
          <Keyboard size={13} />
          Shortcuts
        </button>
      </div>

      {/* Ribbon body */}
      <div
        style={{
          display: "flex",
          alignItems: "stretch",
          gap: 8,
          padding: "7px 10px 8px",
          borderTop: "1px solid var(--line)",
          background: "#232b36",
          overflowX: "auto",
        }}
      >
        {RIBBON_GROUPS[activeTab].map((group) => (
          <div
            key={group.label}
            style={{
              display: "flex",
              flexDirection: "column",
              padding: "2px 8px 4px",
              borderRadius: 8,
              border: "1px solid var(--line)",
              background: "rgba(0,0,0,0.16)",
            }}
          >
            <div style={{ display: "flex", gap: 2, flex: 1, alignItems: "center" }}>
              {group.commands.map((name) => (
                <RibbonCommandButton key={name} name={name} onRunCommand={onRunCommand} />
              ))}
            </div>
            <div
              style={{
                textAlign: "center",
                fontSize: 9,
                fontWeight: 700,
                letterSpacing: "0.08em",
                textTransform: "uppercase",
                color: "var(--text-3)",
                paddingTop: 3,
              }}
            >
              {group.label}
            </div>
          </div>
        ))}

        <span style={{ flex: 1, minWidth: 8 }} />

        {/* Display mode + layout + gumball quick controls */}
        <div
          style={{
            display: "flex",
            flexDirection: "column",
            justifyContent: "center",
            gap: 5,
            flex: "none",
          }}
        >
          <div
            role="group"
            aria-label="Display mode"
            style={{
              display: "flex",
              gap: 2,
              padding: 3,
              borderRadius: 8,
              background: "#0d1117",
              border: "1px solid var(--line)",
            }}
          >
            {DISPLAY_MODES.map(({ mode, command, icon: Icon }) => (
              <button
                key={mode}
                type="button"
                aria-pressed={displayMode === mode}
                title={tooltipFor(command)}
                onClick={() => onRunCommand(command)}
                style={segBtn(displayMode === mode)}
              >
                <Icon size={12} />
                {command}
              </button>
            ))}
          </div>
          <div style={{ display: "flex", gap: 6 }}>
            <div
              role="group"
              aria-label="Viewport layout"
              style={{
                display: "flex",
                gap: 2,
                padding: 3,
                borderRadius: 8,
                background: "#0d1117",
                border: "1px solid var(--line)",
              }}
            >
              <button
                type="button"
                aria-pressed={viewportLayout === "single"}
                title="Single Perspective viewport [Perspective]"
                onClick={() => onRunCommand("Perspective")}
                style={segBtn(viewportLayout === "single")}
              >
                <Monitor size={12} />
                Single
              </button>
              <button
                type="button"
                aria-pressed={viewportLayout === "4view"}
                title={tooltipFor("4View")}
                onClick={() => onRunCommand("4View")}
                style={segBtn(viewportLayout === "4view")}
              >
                <LayoutDashboard size={12} />
                4View
              </button>
            </div>
            <button
              type="button"
              aria-pressed={gumballEnabled}
              title={`${tooltipFor("Gumball")} — currently ${gumballEnabled ? "on" : "off"}`}
              onClick={() => onRunCommand("Gumball")}
              style={{
                display: "inline-flex",
                alignItems: "center",
                gap: 5,
                padding: "4px 10px",
                borderRadius: 8,
                border: "1px solid var(--line)",
                background: gumballEnabled ? "var(--accent-soft)" : "#0d1117",
                color: gumballEnabled ? "#fff" : "var(--text-2)",
                fontSize: 11,
                fontWeight: gumballEnabled ? 700 : 600,
                whiteSpace: "nowrap",
              }}
            >
              <Axis3d size={12} />
              Gumball
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

const SIDEBAR_ITEMS: { command: string; label: string }[] = [
  { command: "SelAll", label: "Select" },
  { command: "Line", label: "Line" },
  { command: "Polyline", label: "Polyline" },
  { command: "Circle", label: "Circle" },
  { command: "Rectangle", label: "Rectangle" },
  { command: "InterpCrv", label: "NURBS" },
  { command: "Box", label: "Box" },
  { command: "Cylinder", label: "Cylinder" },
  { command: "Sphere", label: "Sphere" },
  { command: "Cone", label: "Cone" },
  { command: "Torus", label: "Torus" },
  { command: "ExtrudeCrv", label: "ExtrudeCrv" },
  { command: "Pipe", label: "Pipe" },
  { command: "Move", label: "Move" },
  { command: "Copy", label: "Copy" },
  { command: "Rotate", label: "Rotate" },
  { command: "Scale", label: "Scale" },
  { command: "Mirror", label: "Mirror" },
  { command: "ArrayLinear", label: "ArrayLinear" },
  { command: "ArrayPolar", label: "ArrayPolar" },
  { command: "BooleanUnion", label: "BooleanUnion" },
  { command: "ZoomExtents", label: "ZoomExtents" },
  { command: "Hide", label: "Hide" },
  { command: "Show", label: "Show" },
];

export function RhinoLeftSidebar(props: RhinoLeftSidebarProps): JSX.Element {
  const { activeCommand, onRunCommand } = props;
  const activeSpec = activeCommand ? findCommandSpec(activeCommand) : null;
  const activeName = (activeSpec?.name ?? activeCommand ?? "").toLowerCase();

  return (
    <nav
      aria-label="Rhino tool palette"
      style={{
        flex: "none",
        width: 100,
        minHeight: 0,
        overflowY: "auto",
        background: "var(--bg-2)",
        borderRight: "1px solid #05070a",
        padding: "7px 6px 9px",
      }}
    >
      <div
        style={{
          display: "flex",
          alignItems: "center",
          gap: 5,
          padding: "0 3px 7px",
          fontSize: 10,
          fontWeight: 800,
          letterSpacing: "0.09em",
          textTransform: "uppercase",
          color: "var(--text-3)",
        }}
      >
        <MousePointer2 size={12} />
        Tools
      </div>
      <div
        style={{
          display: "grid",
          gridTemplateColumns: "1fr 1fr",
          gap: 4,
        }}
      >
        {SIDEBAR_ITEMS.map(({ command, label }) => {
          const Icon = iconForCommand(command);
          const isActive = activeName !== "" && activeName === command.toLowerCase();
          return (
            <button
              key={command}
              type="button"
              aria-pressed={isActive}
              title={tooltipFor(command)}
              onClick={() => onRunCommand(command)}
              style={{
                display: "flex",
                flexDirection: "column",
                alignItems: "center",
                justifyContent: "center",
                gap: 3,
                minHeight: 50,
                padding: "6px 1px 4px",
                borderRadius: 7,
                border: "1px solid",
                borderColor: isActive ? "var(--accent)" : "transparent",
                background: isActive ? "#26364a" : "transparent",
                color: isActive ? "#bfe3ff" : "var(--text-1)",
              }}
              onMouseEnter={(e) => {
                if (!isActive) {
                  e.currentTarget.style.background = "#202833";
                  e.currentTarget.style.borderColor = "var(--line-strong)";
                }
              }}
              onMouseLeave={(e) => {
                if (!isActive) {
                  e.currentTarget.style.background = "transparent";
                  e.currentTarget.style.borderColor = "transparent";
                }
              }}
            >
              <Icon size={17} />
              <span
                style={{
                  width: "100%",
                  fontSize: 8.5,
                  lineHeight: 1.1,
                  textAlign: "center",
                  overflow: "hidden",
                  textOverflow: "ellipsis",
                  whiteSpace: "nowrap",
                }}
              >
                {label}
              </span>
            </button>
          );
        })}
      </div>
    </nav>
  );
}
