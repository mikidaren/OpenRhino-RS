import type { CSSProperties } from "react";
import {
  ArrowUpDown,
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
  Minimize2,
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
  Settings,
  Shell,
  Shuffle,
  Snowflake,
  SquareDashed,
  Spline,
  Sun,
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
  /** Opens the Rhino Options dialog (Ctrl+,). Falls back to running
      the `Options` command when omitted. */
  onOpenOptions?: () => void;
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
    case "PushPull":
      return ArrowUpDown;
    case "Inset":
      return Minimize2;
    case "Options":
      return Settings;
    case "ViewCaptureToFile":
      return Camera;
    case "Sun":
      return Sun;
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
    case "Arctic":
      return Snowflake;
    case "Technical":
      return DraftingCompass;
    case "Pen":
      return PenTool;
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
    { label: "File & Options", commands: ["Options", "ViewCaptureToFile", "Import", "ExportSTEP"] },
  ],
  Curve: [
    { label: "Draw", commands: ["Line", "Polyline", "InterpCrv", "Circle", "Arc", "Rectangle", "Polygon"] },
    { label: "More", commands: ["Helix"] },
    { label: "Solid From Curve", commands: ["ExtrudeCrv", "Pipe", "Revolve", "Loft"] },
  ],
  Solid: [
    { label: "Primitives", commands: ["Box", "Cylinder", "Sphere", "Cone", "Torus", "Plane"] },
    { label: "Build", commands: ["ExtrudeCrv", "Revolve", "Loft", "Pipe", "TwistTower", "Pavilion", "Flange"] },
    { label: "Sub-Object", commands: ["PushPull", "Inset"] },
    { label: "Boolean", commands: ["BooleanUnion", "BooleanDifference", "BooleanIntersection"] },
  ],
  Transform: [
    { label: "Transform", commands: ["Move", "Copy", "Rotate", "Scale", "Scale1D", "Mirror", "Twist"] },
    { label: "Array", commands: ["ArrayLinear", "ArrayPolar"] },
    { label: "Edit", commands: ["Join", "Delete", "Undo", "Redo"] },
  ],
  Display: [
    { label: "View", commands: ["ZoomExtents", "ZoomSelected", "4View", "Top", "Front", "Right", "Perspective"] },
    { label: "Display Mode", commands: ["Shaded", "Wireframe", "Ghosted", "XRay", "Rendered", "Arctic", "Technical", "Pen"] },
    { label: "Render & Capture", commands: ["Sun", "ViewCaptureToFile", "Options"] },
    { label: "Aids", commands: ["Grid", "Ortho", "Osnap", "Gumball"] },
  ],
  FreeCAD: [
    { label: "FreeCAD Bridge", commands: ["SyncFreeCAD", "Import", "ExportSTEP", "ExportIGES", "ExportOBJ", "ExportSTL"] },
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
  { mode: "arctic", command: "Arctic", icon: Snowflake },
  { mode: "technical", command: "Technical", icon: DraftingCompass },
  { mode: "pen", command: "Pen", icon: PenTool },
];

// Compact 36px ribbon-button geometry (Rhino 9 strip); colours come from CSS.
const ribbonCommandBtnStyle: CSSProperties = {
  display: "flex",
  flexDirection: "column",
  alignItems: "center",
  justifyContent: "center",
  gap: 1,
  minWidth: 44,
  height: 46,
  padding: "3px 3px 2px",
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
      className="rhino-ribbon-command"
      title={tooltipFor(name)}
      onClick={() => onRunCommand(canonical)}
      style={ribbonCommandBtnStyle}
    >
      <span className="rhino-ribbon-command__icon">
        <Icon size={17} strokeWidth={1.7} />
      </span>
      <span className="rhino-ribbon-command__label">{canonical}</span>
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
    onOpenOptions,
  } = props;

  return (
    <div className="rhino-top-toolbar rhino-ribbon">
      {/* 32px tab strip */}
      <div
        role="tablist"
        aria-label="Rhino ribbon tabs"
        className="rhino-top-toolbar__tab-strip rhino-ribbon__tab-strip"
        style={{ height: 32, paddingTop: 3 }}
      >
        {RIBBON_TABS.map(({ id, icon: Icon }) => {
          const active = id === activeTab;
          return (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={active}
              className={`rhino-ribbon-tab${active ? " is-active" : ""}`}
              title={`${id} tab`}
              onClick={() => onTabChange(id)}
              style={{ padding: "4px 10px", fontSize: 11.5 }}
            >
              <span className="rhino-ribbon-tab__icon">
                <Icon size={12} strokeWidth={1.8} />
              </span>
              {id}
            </button>
          );
        })}
        <span style={{ flex: 1 }} />
        <span className="rhino-top-toolbar__actions rhino-ribbon__actions">
          <button
            type="button"
            className="rhino-ribbon-btn rhino-ribbon-btn--freecad"
            title="Open the FreeCAD Live Bridge"
            onClick={onOpenFreeCad}
            style={{ padding: "4px 9px", fontSize: 11 }}
          >
            <SquareDashed size={12} />
            FreeCAD Bridge
          </button>
          <button
            type="button"
            className="rhino-ribbon-btn rhino-ribbon-btn--shortcuts"
            title="Keyboard shortcuts cheat sheet"
            onClick={onOpenShortcuts}
            style={{ padding: "4px 9px", fontSize: 11 }}
          >
            <Keyboard size={12} />
            Shortcuts
          </button>
          <button
            type="button"
            className="rhino-ribbon-btn rhino-ribbon-btn--options"
            title={tooltipFor("Options")}
            aria-label="Rhino Options (Ctrl+,)"
            onClick={() => {
              if (onOpenOptions) onOpenOptions();
              else onRunCommand("Options");
            }}
            style={{ padding: "4px 9px", fontSize: 11 }}
          >
            <Settings size={12} />
            Options
          </button>
        </span>
      </div>

      {/* 36px icon strip body */}
      <div
        className="rhino-top-toolbar__body rhino-ribbon__body"
        style={{ padding: "4px 10px 5px", gap: 6 }}
      >
        {RIBBON_GROUPS[activeTab].map((group) => (
          <div key={group.label} className="rhino-ribbon__group" style={{ padding: "2px 6px 2px" }}>
            <div className="rhino-ribbon__group-btns" style={{ gap: 1 }}>
              {group.commands.map((name) => (
                <RibbonCommandButton key={name} name={name} onRunCommand={onRunCommand} />
              ))}
            </div>
            <div className="rhino-ribbon__group-label" style={{ paddingTop: 1, fontSize: 8.5 }}>
              {group.label}
            </div>
          </div>
        ))}

        <span style={{ flex: 1, minWidth: 8 }} />

        {/* Display mode + layout + gumball quick controls */}
        <div className="rhino-top-toolbar__quick-controls rhino-ribbon__quick-controls" style={{ gap: 3 }}>
          <div role="group" aria-label="Display mode" className="rhino-seg rhino-ribbon-seg" style={{ padding: 2 }}>
            {DISPLAY_MODES.map(({ mode, command, icon: Icon }) => (
              <button
                key={mode}
                type="button"
                className={`rhino-seg__btn rhino-ribbon-seg__btn${displayMode === mode ? " is-active" : ""}`}
                aria-pressed={displayMode === mode}
                title={tooltipFor(command)}
                onClick={() => onRunCommand(command)}
                style={{ padding: "3px 6px", fontSize: 10.5 }}
              >
                <Icon size={11} />
                {command}
              </button>
            ))}
          </div>
          <div style={{ display: "flex", gap: 4 }}>
            <div role="group" aria-label="Viewport layout" className="rhino-seg rhino-ribbon-seg" style={{ padding: 2 }}>
              <button
                type="button"
                className={`rhino-seg__btn rhino-ribbon-seg__btn${viewportLayout === "single" ? " is-active" : ""}`}
                aria-pressed={viewportLayout === "single"}
                title="Single Perspective viewport [Perspective]"
                onClick={() => onRunCommand("Perspective")}
                style={{ padding: "3px 7px", fontSize: 10.5 }}
              >
                <Monitor size={11} />
                Single
              </button>
              <button
                type="button"
                className={`rhino-seg__btn rhino-ribbon-seg__btn${viewportLayout === "4view" ? " is-active" : ""}`}
                aria-pressed={viewportLayout === "4view"}
                title={tooltipFor("4View")}
                onClick={() => onRunCommand("4View")}
                style={{ padding: "3px 7px", fontSize: 10.5 }}
              >
                <LayoutDashboard size={11} />
                4View
              </button>
            </div>
            <button
              type="button"
              className={`rhino-gumball-toggle${gumballEnabled ? " is-on" : ""}`}
              aria-pressed={gumballEnabled}
              title={`${tooltipFor("Gumball")} — currently ${gumballEnabled ? "on" : "off"}`}
              onClick={() => onRunCommand("Gumball")}
              style={{ padding: "3px 8px", fontSize: 10.5 }}
            >
              <Axis3d size={11} />
              Gumball
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

// Exact Rhino Main sidebar order (2-column grid, 24 tools).
const SIDEBAR_ITEMS: { command: string; label: string }[] = [
  { command: "SelAll", label: "Select" },
  { command: "Line", label: "Line" },
  { command: "Polyline", label: "Polyline" },
  { command: "InterpCrv", label: "InterpCrv" },
  { command: "Circle", label: "Circle" },
  { command: "Arc", label: "Arc" },
  { command: "Rectangle", label: "Rectangle" },
  { command: "Polygon", label: "Polygon" },
  { command: "Box", label: "Box" },
  { command: "Cylinder", label: "Cylinder" },
  { command: "Sphere", label: "Sphere" },
  { command: "Cone", label: "Cone" },
  { command: "Plane", label: "Plane" },
  { command: "ExtrudeCrv", label: "Extrude" },
  { command: "PushPull", label: "PushPull" },
  { command: "Inset", label: "Inset" },
  { command: "Pipe", label: "Pipe" },
  { command: "Move", label: "Move" },
  { command: "Copy", label: "Copy" },
  { command: "Rotate", label: "Rotate" },
  { command: "Scale", label: "Scale" },
  { command: "Mirror", label: "Mirror" },
  { command: "ArrayLinear", label: "ArrayLin" },
  { command: "ArrayPolar", label: "ArrayPol" },
  { command: "BooleanUnion", label: "BoolUnion" },
  { command: "ZoomExtents", label: "ZoomExt" },
];

export function RhinoLeftSidebar(props: RhinoLeftSidebarProps): JSX.Element {
  const { activeCommand, onRunCommand } = props;
  const activeSpec = activeCommand ? findCommandSpec(activeCommand) : null;
  const activeName = (activeSpec?.name ?? activeCommand ?? "").toLowerCase();

  return (
    <nav aria-label="Rhino tool palette" className="rhino-left-sidebar">
      <div className="rhino-left-sidebar__header">
        <MousePointer2 size={12} />
        Tools
      </div>
      <div className="rhino-left-sidebar__grid">
        {SIDEBAR_ITEMS.map(({ command, label }) => {
          const Icon = iconForCommand(command);
          const isActive = activeName !== "" && activeName === command.toLowerCase();
          return (
            <button
              key={command}
              type="button"
              className={`rhino-sidebar-btn${isActive ? " is-active" : ""}`}
              aria-pressed={isActive}
              title={tooltipFor(command)}
              onClick={() => onRunCommand(command)}
            >
              <span className="rhino-sidebar-btn__icon">
                <Icon size={17} strokeWidth={1.6} />
              </span>
              <span className="rhino-sidebar-btn__label">{label}</span>
            </button>
          );
        })}
      </div>
    </nav>
  );
}
