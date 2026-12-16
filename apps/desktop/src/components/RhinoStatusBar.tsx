import { useState } from "react";
import type { CSSProperties, ReactNode } from "react";
import { LayoutGrid, Layers, Puzzle } from "lucide-react";
import type { CameraPreset, GumballMode, ModelingAids, OsnapFilters, RhinoUnitSystem, ViewportLayout } from "../types/blueprint";
import { t } from "../i18n/index";
import type { AppLanguage } from "../i18n/index";
import { formatMeasurement, formatStatusCoordinate } from "../core/measurement";
import { useGumballSettings, setGumballSettings, resetGumballPivot } from "../viewport/gumballSettings";

export interface RhinoStatusBarProps {
  cursorPos: [number, number, number];
  units?: RhinoUnitSystem;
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
  /**
   * Optional Rhino 9 selection-filter chip (all optional for full
   * compatibility): `selectionFilterActive` mirrors the filter master
   * switch, `selectionFilterOpen` whether the floating dock is showing,
   * and `onToggleSelectionFilter` toggles the dock (falls back to
   * running the `SelectionFilter` command when omitted).
   */
  onToggleSelectionFilter?: () => void;
  selectionFilterActive?: boolean;
  selectionFilterOpen?: boolean;
  /**
   * Optional Rhino 9 Sun Study chip (all optional for compatibility):
   * `sunStudyActive` mirrors shadows/sun being on, `sunStudyOpen` whether
   * the floating SunStudyPanel dock is showing, and `onToggleSunStudy`
   * toggles it (falls back to running the `Sun` command when omitted).
   */
  onToggleSunStudy?: () => void;
  sunStudyActive?: boolean;
  sunStudyOpen?: boolean;
  /**
   * Optional Q-24B Plugins chip (all optional for compatibility):
   * `pluginsOpen` whether the Plug-in Manager modal is showing,
   * `enabledPluginCount` how many plug-ins are currently enabled, and
   * `onTogglePlugins` opens the manager (falls back to running the
   * `PlugInManager` command when omitted).
   */
  onTogglePlugins?: () => void;
  pluginsOpen?: boolean;
  enabledPluginCount?: number;
  /** Optional Rhino 9 viewport tabs (all optional for full compatibility). */
  activeViewport?: CameraPreset;
  onViewportTabSelect?: (preset: CameraPreset) => void;
  viewportLayout?: ViewportLayout;
  onToggle4View?: () => void;
}

const DEFAULT_OSNAP_FILTERS: OsnapFilters = {
  end: true,
  near: true,
  point: true,
  mid: true,
  cen: true,
  int: false,
  perp: false,
  tan: false,
  quad: false,
  grid: true,
};

type OsnapRowKey = "end" | "near" | "point" | "mid" | "cen" | "int" | "perp" | "tan" | "quad" | "grid";

interface OsnapRowField {
  key: OsnapRowKey;
  en: string;
  zh: string;
  filterKey: keyof OsnapFilters;
  defaultOn: boolean;
  titleEn: string;
  titleZh: string;
}

// Rhino permanent bottom Osnap strip. All 10 kinds wire directly to
// OsnapFilters via onToggleOsnapFilter — no local UI-only state.
const OSNAP_ROW: OsnapRowField[] = [
  { key: "end", en: "End", zh: "端点", filterKey: "end", defaultOn: true, titleEn: "Snap to curve endpoints", titleZh: "捕捉曲线端点" },
  { key: "near", en: "Near", zh: "近点", filterKey: "near", defaultOn: true, titleEn: "Snap to nearest point on curve", titleZh: "捕捉曲线上最近点" },
  { key: "point", en: "Point", zh: "点", filterKey: "point", defaultOn: true, titleEn: "Snap to control points", titleZh: "捕捉控制点" },
  { key: "mid", en: "Mid", zh: "中点", filterKey: "mid", defaultOn: true, titleEn: "Snap to curve midpoints", titleZh: "捕捉曲线中点" },
  { key: "cen", en: "Cen", zh: "中心", filterKey: "cen", defaultOn: true, titleEn: "Snap to centers (circle, arc, sphere)", titleZh: "捕捉中心（圆、圆弧、球体）" },
  { key: "int", en: "Int", zh: "交点", filterKey: "int", defaultOn: false, titleEn: "Snap to curve intersections", titleZh: "捕捉曲线交点" },
  { key: "perp", en: "Perp", zh: "垂足", filterKey: "perp", defaultOn: false, titleEn: "Snap perpendicular to curve", titleZh: "捕捉曲线垂足点" },
  { key: "tan", en: "Tan", zh: "切点", filterKey: "tan", defaultOn: false, titleEn: "Snap tangent to curve", titleZh: "捕捉曲线切点" },
  { key: "quad", en: "Quad", zh: "象限点", filterKey: "quad", defaultOn: false, titleEn: "Snap to quadrant points", titleZh: "捕捉象限点" },
  { key: "grid", en: "Grid", zh: "网格", filterKey: "grid", defaultOn: true, titleEn: "Show the Grid marker when Grid Snap is on", titleZh: "网格捕捉开启时显示 Grid 提示" },
];

const VIEWPORT_TABS: { preset: CameraPreset; en: string; zh: string; command: string }[] = [
  { preset: "perspective", en: "Perspective", zh: "透视", command: "Perspective" },
  { preset: "top", en: "Top", zh: "顶视图", command: "Top" },
  { preset: "front", en: "Front", zh: "前视图", command: "Front" },
  { preset: "right", en: "Right", zh: "右视图", command: "Right" },
  { preset: "bottom", en: "Bottom", zh: "底视图", command: "Bottom" },
  { preset: "back", en: "Back", zh: "后视图", command: "Back" },
  { preset: "left", en: "Left", zh: "左视图", command: "Left" },
  { preset: "isometric", en: "Isometric", zh: "等轴测", command: "Isometric" },
];

function CoordBox({ label, value, colorClass, units, language = "en" }: { label: string; value: number; colorClass: string; units: RhinoUnitSystem; language?: AppLanguage }) {
  const coordinate = formatStatusCoordinate(value, units);
  return (
    <span className="rhino-coord-box" title={`${t(language, "status.cplane", "CPlane")} ${label}: ${coordinate} ${units}`}>
      <span className={`rhino-coord-box__label ${colorClass}`}>{label}</span>
      <span className="rhino-coord-box__value">{coordinate}</span>
    </span>
  );
}

export default function RhinoStatusBar(props: RhinoStatusBarProps): JSX.Element {
  const {
    cursorPos,
    units = "m",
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
    onToggleSelectionFilter,
    selectionFilterActive,
    selectionFilterOpen,
    onToggleSunStudy,
    sunStudyActive,
    sunStudyOpen,
    onTogglePlugins,
    pluginsOpen,
    enabledPluginCount,
    language,
    activeViewport,
    onViewportTabSelect,
    viewportLayout,
    onToggle4View,
  } = props;
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const tr = (key: string, fallback?: string): string => t(lang, key, fallback);
  const snapStep = formatMeasurement(aids.gridSnapStep, 1, units);
  const filters: OsnapFilters = osnapFilters ?? aids.osnapFilters ?? DEFAULT_OSNAP_FILTERS;

  // AutoCPlane has no ModelingAids field; local toggle only.
  const [autoCPlane, setAutoCPlane] = useState(false);

  // Shared Gumball settings (space, 45° snap, pivot reset), kept in a small
  // external store so the viewport and status bar stay in sync.
  const gumballSettings = useGumballSettings();

  const showViewportTabs = Boolean(onViewportTabSelect || activeViewport || onToggle4View || viewportLayout);
  const is4View = viewportLayout === "4view";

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
      title: `${tr("status.gridSnapTitle", "Toggle grid snap")}${aids.gridSnap ? ` (${tr("status.gridSnapStep", "step")} ${snapStep})` : ""}`,
      suffix: aids.gridSnap ? <span className="rhino-aid-toggle__suffix"> {snapStep.split(" ")[0]}</span> : null,
    },
    { key: "ortho", label: tr("status.ortho", "Ortho"), active: aids.ortho, title: tr("status.orthoTitle", "Toggle Ortho (F8)") },
    { key: "planar", label: tr("status.planar", "Planar"), active: aids.planar, title: tr("status.planarTitle", "Toggle Planar mode") },
    { key: "osnap", label: tr("status.osnap", "Osnap"), active: aids.osnap, title: tr("status.osnapTitle", "Toggle object snaps (F3)") },
    { key: "smartTrack", label: tr("status.smartTrack", "SmartTrack"), active: aids.smartTrack, title: tr("status.smartTrackTitle", "Toggle SmartTrack") },
    { key: "showGrid", label: tr("status.grid", "Grid"), active: aids.showGrid, title: tr("status.gridTitle", "Toggle grid display (F7)") },
    {
      key: "recordHistory",
      label: tr("status.recordHistory", "Record History"),
      active: aids.recordHistory,
      title: tr("status.recordHistoryTitle", "Record command history for editing"),
    },
  ];

  const gumballModes: { mode: GumballMode; pill: string; label: string }[] = [
    { mode: "translate", pill: lang === "zh-CN" ? "移动" : "Move", label: tr("status.gumballMove", "Gumball Move") },
    { mode: "rotate", pill: lang === "zh-CN" ? "旋转" : "Rotate", label: tr("status.gumballRotate", "Gumball Rotate") },
    { mode: "scale", pill: lang === "zh-CN" ? "缩放" : "Scale", label: tr("status.gumballScale", "Gumball Scale") },
  ];

  const aidBtn = (toggle: (typeof aidToggles)[number]) => (
    <button
      key={toggle.key}
      type="button"
      style={{ padding: "1px 5px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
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

  const osnapActive = (f: OsnapRowField): boolean =>
    filters[f.filterKey] ?? f.defaultOn;

  return (
    <div className="rhino-status-bar" aria-label={tr("status.aria", "Rhino status bar")}>
      {showViewportTabs && (
        <div className="rhino-status-bar__viewport-tabs" role="tablist" aria-label={tr("status.viewportsAria", "Viewports")}>
          {VIEWPORT_TABS.map(({ preset, en, zh, command }) => {
            const active = !is4View && activeViewport === preset;
            return (
              <button
                key={preset}
                type="button"
                role="tab"
                aria-selected={active}
                className={`rhino-status-tab${active ? " is-active" : ""}`}
                title={command}
                onClick={() => {
                  if (onViewportTabSelect) onViewportTabSelect(preset);
                  else onRunCommand(command);
                }}
              >
                {lang === "zh-CN" ? zh : en}
              </button>
            );
          })}
          <button
            type="button"
            role="tab"
            aria-selected={is4View}
            className={`rhino-status-tab${is4View ? " is-active" : ""}`}
            title={tr("cmd.4View", "4-Viewport")}
            onClick={() => {
              if (onToggle4View) onToggle4View();
              else onRunCommand("4View");
            }}
          >
            4View
          </button>
        </div>
      )}

      {/* Row 1 — CPlane coords, units, layer, modeling aids */}
      <div className="rhino-status-bar__row rhino-status-bar__row--1" style={{ overflowX: "auto", scrollbarWidth: "none" }}>
        <span className="rhino-status-bar__coords" title={`${tr("status.cplane", "CPlane")} x y z (${units})`} style={{ whiteSpace: "nowrap", flexShrink: 0 }}>
          <span className="rhino-status-bar__cplane-label">{tr("status.cplane", "CPlane")}</span>
          <CoordBox label="X" value={cursorPos[0]} units={units} colorClass="rhino-coord-box__label--x" language={lang} />
          <CoordBox label="Y" value={cursorPos[1]} units={units} colorClass="rhino-coord-box__label--y" language={lang} />
          <CoordBox label="Z" value={cursorPos[2]} units={units} colorClass="rhino-coord-box__label--z" language={lang} />
        </span>

        <span className="rhino-status-bar__units" title={`${tr("status.unitsTitle", "Model units")}: ${units}`}>
          {units}
        </span>

        <span className="rhino-status-bar__divider" />

        <span className="rhino-layer-pill" title={`${tr("status.activeLayer", "Active layer")}: ${activeLayer}`}>
          <Layers size={11} className="rhino-layer-pill__icon" />
          <span className="rhino-layer-pill__name">{activeLayer}</span>
        </span>

        <span
          className="rhino-status-bar__selection"
          style={{ whiteSpace: "nowrap", flexShrink: 0 }}
          title={`${selectedCount} ${tr("status.of", "of")} ${totalObjects} ${tr("status.objectsSuffix", "objects")}`}
        >
          <strong className={`rhino-status-bar__selection-count${selectedCount > 0 ? " is-active" : ""}`} style={{ whiteSpace: "nowrap", flexShrink: 0 }}>
            {selectedCount} {tr("status.selectedSuffix", "selected")}
          </strong>
          <span className="rhino-status-bar__selection-total" style={{ whiteSpace: "nowrap", flexShrink: 0 }}> / {totalObjects} {tr("status.objectsSuffix", "objects")}</span>
        </span>

        <span className="rhino-status-bar__divider" />

        {aidToggles.slice(0, 5).map(aidBtn)}

        <span className={`rhino-gumball-controls${aids.gumball ? " is-on" : " is-off"}`}>
          <button
            type="button"
            style={{ padding: "1px 5px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
            className={`rhino-aid-toggle${aids.gumball ? " is-active" : ""}`}
            aria-pressed={aids.gumball}
            title={`${tr("status.gumballTitle", "Toggle Gumball widget (F10)")} — ${aids.gumball ? tr("status.on", "on") : tr("status.off", "off")}; ${lang === "zh-CN" ? "拖动箭头移动（运动）、圆弧旋转、手柄缩放；拖动中心移动轴心" : "Drag arrows to move (movement), arcs to rotate (rotation), handles to scale (scaling); drag center to move pivot"}`}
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
                style={{ padding: "1px 5px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
                className={`rhino-gumball-pill${active ? " is-active" : ""}`}
                aria-pressed={active}
                title={`${label} (${pill})`}
                onClick={() => onGumballModeChange(mode)}
              >
                {pill}
              </button>
            );
          })}
          <button
            type="button"
            style={{ padding: "1px 5px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
            className={`rhino-gumball-pill${gumballSettings.space === "object" ? " is-active" : ""}`}
            aria-pressed={gumballSettings.space === "object"}
            aria-label={lang === "zh-CN" ? "切换世界坐标与对象坐标" : "Toggle world and object coordinates"}
            data-testid="status-gumball-space"
            data-space={gumballSettings.space}
            title={
              lang === "zh-CN"
                ? `世界轴/物体轴 — 当前：${gumballSettings.space === "world" ? "世界轴" : "物体轴"}。世界轴始终与 XYZ 对齐；单网格块实例使用插入轴，其余几何体按首个对象的边与法线定向`
                : `World/Object axes — current: ${gumballSettings.space === "world" ? "World" : "Object"}. World stays aligned to XYZ; Object uses the insertion frame for single-mesh blocks, otherwise the first geometry's edge and normal`
            }
            onClick={() => setGumballSettings({ space: gumballSettings.space === "world" ? "object" : "world" })}
          >
            {gumballSettings.space === "world" ? (lang === "zh-CN" ? "世界轴" : "World") : (lang === "zh-CN" ? "物体轴" : "Object")}
          </button>
          <button
            type="button"
            style={{ padding: "1px 5px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
            className={`rhino-gumball-pill${gumballSettings.angleSnap ? " is-active" : ""}`}
            aria-pressed={gumballSettings.angleSnap}
            aria-label={lang === "zh-CN" ? "切换 45° 角度捕捉" : "Toggle 45° angle snap"}
            data-testid="status-gumball-angle-snap"
            title={lang === "zh-CN" ? "角度捕捉 45° — 在 45° 倍数的 3° 内捕捉" : "Angle snap 45° — Snap within 3° of 45° multiples"}
            onClick={() => setGumballSettings({ angleSnap: !gumballSettings.angleSnap })}
          >
            45°
          </button>
          <button
            type="button"
            style={{ padding: "1px 5px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
            className="rhino-gumball-pill"
            aria-label={lang === "zh-CN" ? "重置轴心到选择中心" : "Reset pivot to selection center"}
            data-testid="status-gumball-reset"
            title={
              lang === "zh-CN"
                ? "拖动中心移动轴心；点击复位到选择中心"
                : "Drag center to move pivot; click to reset to selection center"
            }
            onClick={() => resetGumballPivot()}
          >
            {lang === "zh-CN" ? "复位" : "Reset"}
          </button>
        </span>

        {/* Rhino 9 Filter chip: toggles the floating Selection Filter dock,
            lit while the filter master switch is on. */}
        <button
          type="button"
          style={{ padding: "1px 5px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
          className={`rhino-aid-toggle${selectionFilterActive ? " is-active" : ""}`}
          aria-pressed={selectionFilterActive ?? false}
          data-testid="status-selection-filter"
          data-selection-filter-open={selectionFilterOpen ? "true" : "false"}
          title={`${tr("status.selectionFilterTitle", "Toggle the Selection Filter dock (SelectionFilter)")} — ${selectionFilterActive ? tr("status.on", "on") : tr("status.off", "off")}`}
          onClick={() => {
            if (onToggleSelectionFilter) onToggleSelectionFilter();
            else onRunCommand("SelectionFilter");
          }}
        >
          {tr("status.selectionFilter", "Filter")}
        </button>

        {/* Rhino 9 Sun chip: toggles the floating Sun & Shadow Study panel,
            lit while the panel is open / the sun study is active. Compact
            fixed-footprint chip (nowrap + no shrink) so narrow-desktop
            overflow safety is preserved. */}
        <button
          type="button"
          className={`rhino-aid-toggle${(sunStudyOpen ?? sunStudyActive) ? " is-active" : ""}`}
          aria-pressed={sunStudyOpen ?? sunStudyActive ?? false}
          data-testid="status-sun-study"
          data-sun-study-open={sunStudyOpen ? "true" : "false"}
          style={{ padding: "1px 5px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
          title={
            lang === "zh-CN"
              ? "切换太阳与阴影研究面板（Sun）"
              : "Toggle the Sun & Shadow Study panel (Sun)"
          }
          onClick={() => {
            if (onToggleSunStudy) onToggleSunStudy();
            else onRunCommand("Sun");
          }}
        >
          {lang === "zh-CN" ? "太阳 Sun" : "Sun"}
        </button>

        {/* Q-24B Plugins chip: opens the Rhino 9 Plug-in Manager (lazy),
            showing how many plug-ins are currently enabled. Compact
            fixed-footprint chip (nowrap + no shrink). */}
        <button
          type="button"
          className={`rhino-aid-toggle${pluginsOpen ? " is-active" : ""}`}
          aria-pressed={pluginsOpen ?? false}
          data-testid="status-plugins"
          data-plugins-open={pluginsOpen ? "true" : "false"}
          data-enabled-plugins={enabledPluginCount ?? ""}
          style={{ padding: "1px 5px", fontSize: 11, whiteSpace: "nowrap", flexShrink: 0, display: "inline-flex", alignItems: "center", gap: 4 }}
          title={
            lang === "zh-CN"
              ? "打开插件管理器（PlugInManager）"
              : "Open the Plug-in Manager (PlugInManager)"
          }
          onClick={() => {
            if (onTogglePlugins) onTogglePlugins();
            else onRunCommand("PlugInManager");
          }}
        >
          <Puzzle size={11} aria-hidden="true" />
          {lang === "zh-CN" ? "插件 Plugins" : "Plugins"}
          {typeof enabledPluginCount === "number" ? (
            <span className="rhino-aid-toggle__suffix" aria-label={`${enabledPluginCount} enabled`}>
              {enabledPluginCount}
            </span>
          ) : null}
        </button>

        <button
          type="button"
          style={{ padding: "1px 5px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
          className={`rhino-aid-toggle${autoCPlane ? " is-active" : ""}`}
          aria-pressed={autoCPlane}
          title={lang === "zh-CN" ? "切换 AutoCPlane（本地切换）" : "Toggle AutoCPlane"}
          onClick={() => setAutoCPlane((v) => !v)}
        >
          AutoCPlane
        </button>

        {aidToggles.slice(5).map(aidBtn)}

        <span style={{ flex: 1, minWidth: 8 }} />

        <span
          className="rhino-status-bar__runtime"
          title={
            isTauri
              ? tr("status.runtimeTauriTitle", "Tauri desktop runtime — commands run in the Rust core")
              : tr("status.runtimeBrowserTitle", "Browser preview runtime — lightweight JS evaluator bridge")
          }
        >
          <span className={`rhino-status-bar__runtime-dot${isTauri ? " is-tauri" : " is-browser"}`} />
          {isTauri ? tr("status.runtimeTauri", "Tauri") : tr("status.runtimeBrowser", "Browser")}
        </span>

        <span className="rhino-status-bar__divider" />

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

      {/* Row 2 — permanent Rhino Osnap checkbox strip */}
      <div className="rhino-status-bar__row rhino-status-bar__row--2 rhino-status-bar__osnap-row" style={osnapStyle}>
        <span className="rhino-status-bar__osnap-label" aria-hidden="true">
          <LayoutGrid size={11} />
          Osnap
        </span>
        <span role="group" aria-label={tr("status.osnapFiltersAria", "Osnap filters")} className="rhino-status-bar__osnap-filters">
          {OSNAP_ROW.map((f) => {
            const active = osnapActive(f);
            const effectivelyOn = active && aids.osnap && (f.key !== "grid" || aids.gridSnap);
            return (
              <button
                key={f.key}
                type="button"
                className={`rhino-osnap-check${effectivelyOn ? " is-active" : ""}`}
                aria-pressed={active}
                title={`${lang === "zh-CN" ? f.titleZh : f.titleEn} (${effectivelyOn ? tr("status.on", "on") : tr("status.off", "off")})`}
                onClick={() => onToggleOsnapFilter?.(f.filterKey)}
              >
                <span className={`rhino-osnap-check__box${effectivelyOn ? " is-on" : ""}`} aria-hidden="true" />
                {f.en}
              </button>
            );
          })}
        </span>
        <span style={{ flex: 1, minWidth: 8 }} />
        <span className="rhino-status-bar__osnap-hint">{aids.osnap ? tr("status.osnapTitle", "Toggle object snaps (F3)") : tr("status.off", "off")}</span>
      </div>
    </div>
  );
}
