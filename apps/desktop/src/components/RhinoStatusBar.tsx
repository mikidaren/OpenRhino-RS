import { useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { RhinoOsnapBar } from "./RhinoOsnapBar";
import type { ReactNode } from "react";
import { Puzzle } from "lucide-react";
import { RhinoStatusLayerMenu, type RhinoStatusLayer } from "./RhinoStatusLayerMenu";
import type { CameraPreset, GumballMode, ModelingAids, OsnapFilters, RhinoUnitSystem, ViewportLayout } from "../types/blueprint";
import { t } from "../i18n/index";
import type { AppLanguage } from "../i18n/index";
import { formatMeasurement, formatStatusCoordinate } from "../core/measurement";
import { useGumballSettings, setGumballSettings, resetGumballPivot } from "../viewport/gumballSettings";

export interface RhinoStatusBarProps {
  cursorPos: [number, number, number];
  units?: RhinoUnitSystem;
  activeLayer: string;
  layers?:readonly RhinoStatusLayer[];
  onSelectActiveLayer?:(name:string)=>void;
  onOpenLayers?:()=>void;
  /** Measured camera focal length in millimetres, or null outside perspective adjustment. */
  focalLengthMm?:number|null;
  aids: ModelingAids;
  selectedCount: number;
  totalObjects: number;
  lastCommand: string | null;
  isTauri: boolean;
  autosaveStatus?:import("../app/localAutosave").RecoveryStatus;
  onRestoreAutosave?:()=>void;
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
  onToggleOsnapProject?: () => void;
  osnapDockingEnabled?: boolean;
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

const focalFormats={en:new Intl.NumberFormat("en",{maximumFractionDigits:1}),
  "zh-CN":new Intl.NumberFormat("zh-CN",{maximumFractionDigits:1})};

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
    activeLayer,layers,onSelectActiveLayer,onOpenLayers,focalLengthMm,
    aids,
    selectedCount,
    totalObjects,
    lastCommand,
    autosaveStatus,onRestoreAutosave,
    isTauri,
    onToggleAid,
    onGumballModeChange,
    onRunCommand,
    osnapFilters,
    onToggleOsnapFilter,
    onToggleOsnapProject,
    osnapDockingEnabled,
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
  const focalCaption=typeof focalLengthMm==="number"&&Number.isFinite(focalLengthMm)&&focalLengthMm>0
    ?tr("status.focalLength")+(lang==="zh-CN"?"：":": ")+focalFormats[lang].format(focalLengthMm)+" mm":null;
  const statusRef = useRef<HTMLDivElement>(null);
  const [tabsDock, setTabsDock] = useState<HTMLElement | null>(null);
  useEffect(() => {
    const dock = document.getElementById("rhino-viewport-tabs-dock");
    if (dock !== tabsDock) setTabsDock(dock);
  });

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
    { key: "ortho", label: tr("status.ortho", "Ortho"), active: aids.ortho, title: tr("status.orthoTitle", "Toggle Ortho") },
    { key: "planar", label: tr("status.planar", "Planar"), active: aids.planar, title: tr("status.planarTitle", "Toggle Planar mode") },
    { key: "osnap", label: tr("status.osnap", "Osnap"), active: aids.osnap, title: tr("status.osnapTitle", "Toggle object snaps") },
    { key: "smartTrack", label: tr("status.smartTrack", "SmartTrack"), active: aids.smartTrack, title: tr("status.smartTrackTitle", "Toggle SmartTrack") },
    { key: "showGrid", label: tr("status.grid", "Grid"), active: aids.showGrid, title: tr("status.gridTitle", "Toggle grid display") },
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

  const tabRow = showViewportTabs && (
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
  );

  return (
    <div ref={statusRef} className="rhino-status-bar" aria-label={tr("status.aria", "Rhino status bar")}>
      {tabsDock ? createPortal(tabRow, tabsDock) : osnapDockingEnabled ? null : tabRow}
      <RhinoOsnapBar aids={aids} filters={osnapFilters ?? aids.osnapFilters} statusRef={statusRef}
        zh={lang === "zh-CN"} dockingEnabled={osnapDockingEnabled} onToggleFilter={onToggleOsnapFilter} onToggleProject={onToggleOsnapProject}
        onToggleMaster={() => onToggleAid("osnap")} />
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

        <RhinoStatusLayerMenu activeLayer={activeLayer} language={lang} layers={layers}
          onSelectActiveLayer={onSelectActiveLayer} onOpenLayers={onOpenLayers}/>
        {focalCaption&&<span className="rhino-status-bar__units" data-testid="rhino-focal-length" title={focalCaption}>{focalCaption}</span>}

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
            title={`${tr("status.gumballTitle", "Toggle Gumball widget")} — ${aids.gumball ? tr("status.on", "on") : tr("status.off", "off")}; ${lang === "zh-CN" ? "拖动箭头移动（运动）、圆弧旋转、手柄缩放；拖动中心移动轴心" : "Drag arrows to move (movement), arcs to rotate (rotation), handles to scale (scaling); drag center to move pivot"}`}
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
            className={`rhino-gumball-pill${gumballSettings.space !== "world" ? " is-active" : ""}`}
            aria-pressed={gumballSettings.space !== "world"}
            aria-label={lang === "zh-CN" ? "切换世界/对象/工作平面坐标" : "Cycle world, object, and CPlane coordinates"}
            data-testid="status-gumball-space"
            data-space={gumballSettings.space}
            title={
              lang === "zh-CN"
                ? `世界轴/物体轴/工作平面 — 当前：${gumballSettings.space === "world" ? "世界轴" : gumballSettings.space === "cplane" ? "工作平面" : "物体轴"}`
                : `World/Object/CPlane axes — current: ${gumballSettings.space === "world" ? "World" : gumballSettings.space === "cplane" ? "CPlane" : "Object"}`
            }
            onClick={() => setGumballSettings({ space: gumballSettings.space === "world" ? "object" : gumballSettings.space === "object" ? "cplane" : "world" })}
          >
            {gumballSettings.space === "world" ? (lang === "zh-CN" ? "世界轴" : "World") : gumballSettings.space === "cplane" ? (lang === "zh-CN" ? "工作平面" : "CPlane") : (lang === "zh-CN" ? "物体轴" : "Object")}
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
          className="rhino-aid-toggle"
          title={lang === "zh-CN" ? "自动对齐工作平面（AutoAlignCPlane）" : "Align the construction plane (AutoAlignCPlane)"}
          onClick={() => onRunCommand("AutoAlignCPlane")}
        >
          {lang === "zh-CN" ? "自动对齐工作平面" : "AutoCPlane"}
        </button>

        {aidToggles.slice(5).map(aidBtn)}

        <button
          type="button"
          className="rhino-aid-toggle rhino-aid-toggle--planned"
          style={{ padding: "1px 5px", flexShrink: 0, whiteSpace: "nowrap" }}
          disabled
          aria-disabled="true"
          title={lang === "zh-CN" ? "选取上锁的物件（规划中）" : "Select locked objects (Planned)"}
        >
          {lang === "zh-CN" ? "选取上锁的物件" : "Select locked objects"}
        </button>

        {autosaveStatus&&onRestoreAutosave&&<button type="button" className="rhino-last-command" data-testid="autosave-status"
          title={(autosaveStatus.message??(language==="zh-CN"?"选择本地恢复快照":"Choose local recovery snapshots"))+
            (autosaveStatus.savedAt?" · "+(language==="zh-CN"?"上次成功 ":"Last successful ")+new Date(autosaveStatus.savedAt).toLocaleString():"")}
          onClick={onRestoreAutosave} style={{whiteSpace:"nowrap",color:autosaveStatus.kind==="failed"?"#e08b43":undefined}}>
          {language==="zh-CN"?"自动保存":"Autosave"}: {autosaveStatus.kind==="failed"?(language==="zh-CN"?"失败":"Failed"):
            autosaveStatus.kind==="pending"?(language==="zh-CN"?"等待":"Pending"):
            autosaveStatus.savedAt?new Date(autosaveStatus.savedAt).toLocaleTimeString(language==="zh-CN"?"zh-CN":"en-US",{hour:"2-digit",minute:"2-digit",second:"2-digit"}):(language==="zh-CN"?"就绪":"Ready")}
          {autosaveStatus.kind==="saved"&&autosaveStatus.source==="app-cache"?(language==="zh-CN"?" · 应用缓存":" · App cache"):
            autosaveStatus.kind==="saved"&&autosaveStatus.source==="native"?(language==="zh-CN"?" · 本地数据":" · App data"):""}
        </button>}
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

    </div>
  );
}
