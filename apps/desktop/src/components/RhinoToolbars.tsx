import { useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { StandardRibbon } from "./StandardRibbon";
import { RhinoLeftPalette } from "./RhinoLeftPalette";
import { leftToolbarCatalogPartA } from "../rhino/leftToolbarCatalogPartA";
import { leftToolbarCatalogPartB } from "../rhino/leftToolbarCatalogPartB";
import { RhinoCommandTooltip } from "./RhinoCommandTooltip";
import { RhinoCommandHint } from "./RhinoCommandHint";
import { createPortal } from "react-dom";
import { cadTool } from "./CadIcon";
import type { DisplayMode, ViewportLayout } from "../types/blueprint";
import { findCommandSpec } from "../rhino/commands";
import {
  DISPLAY_MODES,
  RIBBON_GROUPS,
  RIBBON_TABS,
  iconForCommand,
  shortLabelForCommand,
} from "../rhino/toolbarConfig";
import { isRibbonCommandPlanned } from "../rhino/ribbonAvailability";
import type { RibbonGroup, RibbonTabId } from "../rhino/toolbarConfig";
import { t } from "../i18n/index";
import type { AppLanguage } from "../i18n/index";

export type { RibbonTabId };

export interface RhinoTopToolbarProps {
  activeTab: RibbonTabId;
  /** Exact edit affordances are visible only while the Rust v2 owner is active. */
  exactAuthority?: boolean;
  onTabChange: (tab: RibbonTabId) => void;
  onPlannedCommand?: (message: string) => void;
  displayMode: DisplayMode;
  viewportLayout: ViewportLayout;
  gumballEnabled: boolean;
  onRunCommand: (cmd: string) => void;
  onOpenShortcuts: () => void;
  /** Opens the Rhino Options dialog (Ctrl+,). Falls back to running
      the `Options` command when omitted. */
  onOpenOptions?: () => void;
  language?: AppLanguage;
}

export interface RhinoLeftSidebarProps {
  onNotice?: (message: string) => void;
  activeCommand: string | null;
  onRunPrimaryBox?: () => void;
  onRunCommand: (cmd: string) => void;
  language?: AppLanguage;
}

const EXACT_RIBBON_CONTEXT = { authority: "exactV2" } as const;
const EXACT_SUBOBJECT_LABELS_ZH: Readonly<Record<string, string>> = {
  OffsetFace: "偏移面",
  MoveEdge: "移动边",
  CutOpening: "曲墙开窗",
  NurbsCurve:"NURBS 曲线", Offset2D:"曲线偏移", Trim2D:"曲线修剪",
  Fillet2D:"平面圆角", Chamfer2D:"平面倒角", JoinCurves:"连接曲线",
};
const ADVANCED_SOLIDS=["FilletEdgeChain","VariableFilletEdge","ShellWithOpenings","SplitHeightfieldByPlane","DoorwayDifference"];
const ADVANCED_DRAWING=["Make2DSVG","Make2DDXF","ExportNative3DM"];
const EXACT_CURVE_COMMANDS = ["NurbsCurve","Offset2D","Trim2D","Fillet2D","Chamfer2D","JoinCurves"] as const;
const EXACT_SUBOBJECT_COMMANDS = ["OffsetFace", "MoveEdge", "CutOpening", "FilletEdge", "ChamferEdge", "Shell", "OffsetSolid"] as const;

function insertAfter(commands: readonly string[], anchor: string, extra: readonly string[]): string[] {
  const index = commands.indexOf(anchor);
  if (index < 0) return Array.from(new Set([...commands, ...extra]));
  return Array.from(new Set([...commands.slice(0, index + 1), ...extra, ...commands.slice(index + 1)]));
}

/** Ribbon entries for a group, with exact-authority injections when active. */
function ribbonCommands(tab: RibbonTabId, group: RibbonGroup, exactAuthority: boolean): readonly string[] {
  if (!exactAuthority) return group.commands;
  if (tab === "Solid" && group.label === "Sub-Object")
    return Array.from(new Set([...group.commands, ...EXACT_SUBOBJECT_COMMANDS, ...ADVANCED_SOLIDS]));
  if (tab === "Drafting" && group.label === "Drawing")
    return [...group.commands, ...ADVANCED_DRAWING];
  if (tab === "Curve" && group.label === "Curve Edit")
    return [...group.commands, ...EXACT_CURVE_COMMANDS];
  if (tab === "Surface" && group.label === "Create")
    return insertAfter(group.commands, "Plane", ["Plane3Point", "PlaneVertical"]);
  if (tab === "Solid" && group.label === "Build")
    return insertAfter(group.commands, "ExtrudeCrv", ["ExtrudeCrvSolid"]);
  return group.commands;
}

const rhinoToolbarIconSize = (baseline: number) => baseline * 1.25;
// Multi-tone CadIcon glyphs for the top-bar actions, quick controls and gumball.
const SaveGlyph = cadTool("saveDisk");
const OpenGlyph = cadTool("openFolder");
const ShortcutsGlyph = cadTool("shortcutsKey");
const OptionsGlyph = cadTool("optionsGear");
const SingleViewGlyph = cadTool("viewPersp");
const FourViewGlyph = cadTool("fourView");
const GumballGlyph = cadTool("gumball");

// Rhino 9 compact ribbon button: a 20px icon over an 8px label, all
// inside the 34px single-row icon strip. Colours come from CSS.
const ribbonCommandBtnStyle: CSSProperties = {
  display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center",
  gap: 0, boxSizing: "border-box", width: "var(--rhino9-slot, 24px)",
  minWidth: "var(--rhino9-slot, 24px)", height: "var(--rhino9-slot, 24px)", padding: "0 2px",
  flexShrink: 0, whiteSpace: "nowrap", overflow: "hidden",
};

function RibbonCommandButton({
  name,
  tab,
  onRunCommand,
  language = "en",
  exactAuthority = false,
  onPlannedCommand,
}: {
  name: string;
  tab: RibbonTabId;
  onRunCommand: (cmd: string) => void;
  language?: AppLanguage;
  exactAuthority?: boolean;
  onPlannedCommand?: (message: string) => void;
}) {
  const spec = findCommandSpec(name, undefined, exactAuthority ? EXACT_RIBBON_CONTEXT : undefined);
  const canonical = spec?.name ?? name;
  const Icon = iconForCommand(canonical);
  const planned = isRibbonCommandPlanned(tab, canonical, exactAuthority);
  return (
    <RhinoCommandHint command={name} language={language} planned={planned} tier={planned ? "P2" : undefined}>
      <button
        type="button"
        className="rhino-ribbon-command"
        aria-label={name}
        aria-disabled={planned || undefined}
        onClick={(e) => {
          /* Blur: a focused button would swallow Space/Enter as a re-click. */
          e.currentTarget.blur();
          if (planned) {
            onPlannedCommand?.(language === "zh-CN"
              ? `${canonical}：此命令暂未接入当前精确建模内核，暂未启用。`
              : `${canonical}: This command is not yet enabled in the current exact kernel.`);
          } else onRunCommand(canonical);
        }}
        style={planned ? { ...ribbonCommandBtnStyle, opacity: 0.35, filter: "grayscale(1)" } : ribbonCommandBtnStyle}
      >
        <span className="rhino-ribbon-command__icon">
          <Icon size={16} strokeWidth={1.6} />
        </span>
        <span className="rhino-ribbon-command__label" style={{ maxWidth: "100%" }}>
          {(exactAuthority && (ADVANCED_SOLIDS.includes(canonical)||ADVANCED_DRAWING.includes(canonical)) && t(language,"feature.label."+canonical)) || (exactAuthority && language === "zh-CN" && EXACT_SUBOBJECT_LABELS_ZH[canonical]) || shortLabelForCommand(canonical, language)}
        </span>
      </button>
    </RhinoCommandHint>
  );
}

export function RhinoTopToolbar(props: RhinoTopToolbarProps): JSX.Element {
  const {
    activeTab,
    exactAuthority = false,
    onTabChange,
    onPlannedCommand,
    displayMode,
    viewportLayout,
    gumballEnabled,
    onRunCommand,
    onOpenShortcuts,
    onOpenOptions,
    language,
  } = props;
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const tr = (key: string, fallback?: string): string => t(lang, key, fallback);

  const [tabPickerOpen, setTabPickerOpen] = useState(false);
  const tabPickerButton = useRef<HTMLButtonElement>(null);
  const [modeMenuOpen, setModeMenuOpen] = useState(false);
  const [modeMenuPos, setModeMenuPos] = useState<{ left: number; top: number; maxHeight: number } | null>(null);
  const modeMenuRef = useRef<HTMLDivElement | null>(null);
  const modeMenuPortalRef = useRef<HTMLDivElement | null>(null);
  const activeModeSpec = DISPLAY_MODES.find((m) => m.mode === displayMode) ?? DISPLAY_MODES[0];
  const ActiveModeIcon = activeModeSpec.icon;

  useLayoutEffect(() => {
    if (!tabPickerOpen) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      const picker = document.getElementById("rhino-toolbar-picker");
      if (picker?.contains(target) || tabPickerButton.current?.contains(target)) return;
      setTabPickerOpen(false);
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    return () => document.removeEventListener("pointerdown", onPointerDown, true);
  }, [tabPickerOpen]);
  useLayoutEffect(() => {
    if (!modeMenuOpen) return;
    const reposition = () => {
      const anchor = modeMenuRef.current;
      if (!anchor) return;
      const rect = anchor.getBoundingClientRect();
      const menu = modeMenuPortalRef.current;
      const width = menu?.offsetWidth ?? 136;
      const estimatedHeight = Math.min(320, DISPLAY_MODES.length * 22 + 8);
      const height = Math.min(320, menu?.offsetHeight ?? estimatedHeight);
      const clamp = (v: number, max: number) => Math.max(8, Math.min(v, max));
      const left = clamp(rect.right - width, window.innerWidth - width - 8);
      const spaceBelow = window.innerHeight - rect.bottom - 3 - 8;
      const spaceAbove = rect.top - 3 - 8;
      const below = height <= spaceBelow || spaceBelow >= spaceAbove;
      const top = below ? rect.bottom + 3 : Math.max(8, rect.top - height - 3);
      setModeMenuPos({
        left,
        top,
        maxHeight: Math.max(80, Math.min(320, window.innerHeight - top - 8)),
      });
    };
    reposition();
    const raf = requestAnimationFrame(reposition);
    window.addEventListener("resize", reposition);
    window.addEventListener("scroll", reposition, true);
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (modeMenuRef.current?.contains(target) || modeMenuPortalRef.current?.contains(target)) return;
      setModeMenuOpen(false);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setModeMenuOpen(false);
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKey, true);
    return () => {
      cancelAnimationFrame(raf);
      window.removeEventListener("resize", reposition);
      window.removeEventListener("scroll", reposition, true);
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKey, true);
    };
  }, [modeMenuOpen]);

  return (
    <div className="rhino-top-toolbar rhino-ribbon" style={{ position: "relative" }}>
      {/* The profile stays reachable even when the ribbon tabs scroll. */}
      <div className="viewport-profile-row">
      <div
        role="tablist"
        aria-label="Rhino ribbon tabs"
        className="rhino-top-toolbar__tab-strip rhino-ribbon__tab-strip"
        style={{ height: "var(--rhino9-tab-height, 22px)", overflowX: "auto", flexWrap: "nowrap" }}
      >
        {RIBBON_TABS.map(({ id, icon: Icon, en, zh }) => {
          const active = id === activeTab;
          const tabLabel = lang === "zh-CN" ? zh : en;
          return (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={active}
              className={`rhino-ribbon-tab${active ? " is-active" : ""}`}
              title={`${tabLabel} ${tr("ribbon.tabTitleSuffix", "tab")}`}
              onClick={(e) => {
                e.currentTarget.blur();
                onTabChange(id);
              }}
              style={{ height: "100%", padding: "0 8px", fontSize: "var(--rhino9-tab-font, 9px)", flexShrink: 0, whiteSpace: "nowrap" }}
            >
              <span className="rhino-ribbon-tab__icon">
                <Icon size={11} strokeWidth={1.7} />
              </span>
              {tabLabel}
            </button>
          );
        })}
        </div>
        <RhinoCommandTooltip command={lang === "zh-CN" ? "选择工具栏" : "Choose toolbar"} language={lang} description={lang === "zh-CN" ? "打开分类列表，切换功能区工具栏。" : "Open the list of tool categories and switch ribbon tabs."}><button ref={tabPickerButton} type="button" className="rhino-ribbon-tab"
          aria-label={lang === "zh-CN" ? "选择工具栏" : "Choose toolbar"}
          aria-expanded={tabPickerOpen} aria-controls="rhino-toolbar-picker"
          onKeyDown={event => {
            if (event.key === "Escape" && tabPickerOpen) { event.stopPropagation(); setTabPickerOpen(false); }
          }}
          onClick={(e) => { setTabPickerOpen(open => !open); if (e.detail !== 0) e.currentTarget.blur(); }}>+</button></RhinoCommandTooltip>
        <span style={{ flex: 1 }} />
        <span className="rhino-top-toolbar__actions rhino-ribbon__actions">
          {activeTab !== "Standard" && <>
          <RhinoCommandHint command="Save" language={lang}>
            <button
              type="button"
              className="rhino-ribbon-btn rhino-ribbon-btn--save"
              aria-label={tr("topbar.save", "Save")}
              onClick={(e) => {
                e.currentTarget.blur();
                onRunCommand("Save");
              }}
              style={{ padding: "2px 7px", flexShrink: 0, whiteSpace: "nowrap" }}
            >
              <SaveGlyph size={11} />
              {tr("topbar.save", "Save")}
            </button>
          </RhinoCommandHint>
          <RhinoCommandHint command="Open" language={lang}>
            <button
              type="button"
              className="rhino-ribbon-btn rhino-ribbon-btn--open"
              aria-label={tr("topbar.open", "Open")}
              onClick={(e) => {
                e.currentTarget.blur();
                onRunCommand("Open");
              }}
              style={{ padding: "2px 7px", flexShrink: 0, whiteSpace: "nowrap" }}
            >
              <OpenGlyph size={11} />
              {tr("topbar.open", "Open")}
            </button>
          </RhinoCommandHint>
          </>}
          <RhinoCommandHint command="Help" language={lang}>
            <button
              type="button"
              className="rhino-ribbon-btn rhino-ribbon-btn--shortcuts"
              onClick={(e) => {
                e.currentTarget.blur();
                onOpenShortcuts();
              }}
              style={{ padding: "2px 7px", flexShrink: 0, whiteSpace: "nowrap" }}
            >
              <ShortcutsGlyph size={11} />
              {tr("topbar.shortcuts", "Shortcuts")}
            </button>
          </RhinoCommandHint>
          <RhinoCommandHint command="Options" language={lang}>
            <button
              type="button"
              className="rhino-ribbon-btn rhino-ribbon-btn--options"
              aria-label={tr("topbar.optionsAria", "Rhino Options (Ctrl+,)")}
              onClick={(e) => {
                e.currentTarget.blur();
                if (onOpenOptions) onOpenOptions();
                else onRunCommand("Options");
              }}
              style={{ padding: "2px 7px", flexShrink: 0, whiteSpace: "nowrap" }}
            >
              <OptionsGlyph size={11} />
              {tr("topbar.options", "Options")}
            </button>
          </RhinoCommandHint>
        </span>
      </div>

      <div id="rhino-toolbar-picker" hidden={!tabPickerOpen} role="group"
        aria-label={lang === "zh-CN" ? "工具栏列表" : "Toolbar list"}
        style={{ display: tabPickerOpen ? "grid" : "none", gridTemplateColumns: "repeat(3, max-content)",
          position: "absolute", top: "var(--rhino9-tab-height, 22px)", right: 0, zIndex: 30,
          gap: 3, padding: 6, background: "var(--bg-3)", border: "1px solid var(--line)" }}
        onKeyDown={event => {
          if (event.key === "Escape") { event.stopPropagation(); setTabPickerOpen(false); tabPickerButton.current?.focus(); }
        }}>
        {RIBBON_TABS.map(({id, en, zh}) => <button key={id} type="button" aria-pressed={id === activeTab}
          onClick={(e) => {
            onTabChange(id); setTabPickerOpen(false);
            if (e.detail === 0) tabPickerButton.current?.focus();
            else e.currentTarget.blur();
          }}>
          {lang === "zh-CN" ? zh : en}
        </button>)}
      </div>
      {/* The legacy minimum must not override the scale-normalized row. */}
      <div className="rhino-top-toolbar__body rhino-ribbon__body" style={{ height: "var(--rhino9-tool-row, 30px)", minHeight: "var(--rhino9-tool-row, 30px)", boxSizing: "border-box", padding: "0 6px", gap: 4, overflowX: "auto" }}>
        {activeTab === "Standard" ? <StandardRibbon lang={lang} run={onRunCommand} exactAuthority={exactAuthority} onPlannedCommand={onPlannedCommand} /> : RIBBON_GROUPS[activeTab].map((group) => (
          <div
            key={group.label}
            className="rhino-ribbon__group"
            style={{ padding: "0 5px" }}
          >
            <div className="rhino-ribbon__group-btns" style={{ gap: 1 }}>
              {(ribbonCommands(activeTab, group, exactAuthority)).map((name) => (
                <RibbonCommandButton key={name} name={name} tab={activeTab} onRunCommand={onRunCommand} onPlannedCommand={onPlannedCommand} language={lang} exactAuthority={exactAuthority} />
              ))}
            </div>
            <div className="rhino-ribbon__group-label" aria-hidden="true">
              {tr(`ribbon.group.${group.label.toLowerCase().replace(/[^a-z0-9]/g, "")}`, group.label)}
            </div>
          </div>
        ))}

        <span style={{ flex: 1, minWidth: 4 }} />

        {/* Display mode + layout + gumball quick controls */}
        <div className="rhino-top-toolbar__quick-controls rhino-ribbon__quick-controls" style={{ gap: 3 }}>
          <div ref={modeMenuRef} style={{ position: "relative", flexShrink: 0 }}>
            <RhinoCommandHint command={activeModeSpec.command} language={lang}>
              <button
                type="button"
                className="rhino-ribbon-btn"
                aria-haspopup="menu"
                aria-expanded={modeMenuOpen}
                aria-label={tr("ribbon.displayModeAria", "Display mode")}
                onClick={(e) => {
                  e.currentTarget.blur();
                  setModeMenuOpen((open) => !open);
                }}
                style={{
                  display: "inline-flex", alignItems: "center", gap: 4,
                  padding: "2px 7px", whiteSpace: "nowrap",
                }}
              >
                <ActiveModeIcon size={16} />
                {activeModeSpec.command}
                <span aria-hidden="true" style={{ fontSize: 8, opacity: 0.7 }}>▾</span>
              </button>
            </RhinoCommandHint>
            {modeMenuOpen && createPortal(
              <div
                ref={modeMenuPortalRef}
                role="menu"
                aria-label={tr("ribbon.displayModeAria", "Display mode")}
                style={{
                  position: "fixed", left: modeMenuPos?.left ?? 8, top: modeMenuPos?.top ?? 8,
                  zIndex: 1000, minWidth: 136,
                  maxHeight: modeMenuPos?.maxHeight ?? 320, overflowY: "auto",
                  padding: 3,
                  background: "#141922", border: "1px solid #2e3744", borderRadius: 6,
                  boxShadow: "0 10px 28px rgba(0, 0, 0, 0.55)",
                }}
              >
                {DISPLAY_MODES.map(({ mode, command, icon: Icon }) => {
                  const active = mode === displayMode;
                  return (
                    <RhinoCommandHint key={mode} command={command} language={lang}>
                      <button
                        type="button"
                        role="menuitemradio"
                        aria-checked={active}
                        onClick={(e) => {
                          e.currentTarget.blur();
                          setModeMenuOpen(false);
                          onRunCommand(command);
                        }}
                        style={{
                          display: "flex", alignItems: "center", gap: 5, width: "100%",
                          padding: "3px 6px", border: "none", borderRadius: 3,
                          fontSize: 10.5, textAlign: "left", whiteSpace: "nowrap",
                          background: active ? "#1f6feb" : "transparent",
                          color: active ? "#fff" : "#c3cedb",
                        }}
                      >
                        <Icon size={16} />
                        {command}
                      </button>
                    </RhinoCommandHint>
                  );
                })}
              </div>,
              document.body,
            )}
          </div>
          <div style={{ display: "flex", gap: 3 }}>
            <div role="group" aria-label={tr("ribbon.viewportLayoutAria", "Viewport layout")} className="rhino-seg rhino-ribbon-seg" style={{ padding: 1 }}>
              <RhinoCommandHint command="Perspective" language={lang}>
                <button
                  type="button"
                  className={`rhino-seg__btn rhino-ribbon-seg__btn${viewportLayout === "single" ? " is-active" : ""}`}
                  aria-pressed={viewportLayout === "single"}
                  onClick={(e) => {
                    e.currentTarget.blur();
                    onRunCommand("Perspective");
                  }}
                  style={{ padding: "2px 6px" }}
                >
                  <SingleViewGlyph size={11} />
                  {tr("ribbon.single", "Single")}
                </button>
              </RhinoCommandHint>
              <RhinoCommandHint command="4View" language={lang}>
                <button
                  type="button"
                  className={`rhino-seg__btn rhino-ribbon-seg__btn${viewportLayout === "4view" ? " is-active" : ""}`}
                  aria-pressed={viewportLayout === "4view"}
                  onClick={(e) => {
                    e.currentTarget.blur();
                    onRunCommand("4View");
                  }}
                  style={{ padding: "2px 6px" }}
                >
                  <FourViewGlyph size={14} />
                  4View
                </button>
              </RhinoCommandHint>
            </div>
            <RhinoCommandHint command="Gumball" language={lang}>
              <button
                type="button"
                className={`rhino-gumball-toggle${gumballEnabled ? " is-on" : ""}`}
                aria-pressed={gumballEnabled}
                onClick={(e) => {
                  e.currentTarget.blur();
                  onRunCommand("Gumball");
                }}
                style={{ padding: "2px 7px", flexShrink: 0, whiteSpace: "nowrap" }}
              >
                <GumballGlyph size={14} />
                {tr("ribbon.gumball", "Gumball")}
              </button>
            </RhinoCommandHint>
          </div>
        </div>
      </div>
    </div>
  );
}

const leftToolbarGroups = [...leftToolbarCatalogPartA, ...leftToolbarCatalogPartB];

export function RhinoLeftSidebar(props: RhinoLeftSidebarProps): JSX.Element {
  return <RhinoLeftPalette {...props} groups={leftToolbarGroups} />;
}
