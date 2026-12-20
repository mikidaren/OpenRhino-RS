import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import { StandardRibbon } from "./StandardRibbon";
import { commandCopyTooltipEvents,formatRhinoCommandTooltip,useRhinoCommandCopy } from "./commandCopyPresentation";
import { createPortal } from "react-dom";
import {
  Axis3d,
  FolderOpen,
  Keyboard,
  LayoutDashboard,
  Monitor,
  MousePointer2,
  Save,
  Settings,
  X,
} from "lucide-react";
import type { DisplayMode, ViewportLayout } from "../types/blueprint";
import { findCommandSpec } from "../rhino/commands";
import {
  DISPLAY_MODES,
  RIBBON_GROUPS,
  RIBBON_TABS,
  SIDEBAR_SLOTS,
  iconForCommand,
  shortLabelForCommand,
} from "../rhino/toolbarConfig";
import type { RibbonTabId, SidebarSlot } from "../rhino/toolbarConfig";
import { t } from "../i18n/index";
import type { AppLanguage } from "../i18n/index";

export type { RibbonTabId };

export interface RhinoTopToolbarProps {
  activeTab: RibbonTabId;
  /** Exact edit affordances are visible only while the Rust v2 owner is active. */
  exactAuthority?: boolean;
  onTabChange: (tab: RibbonTabId) => void;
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

function tooltipFor(name: string, lang: AppLanguage = "en", exactAuthority = false): string {
  const ordinarySpec = findCommandSpec(name);
  const spec = exactAuthority ? findCommandSpec(name, undefined, EXACT_RIBBON_CONTEXT) : ordinarySpec;
  if (!spec) return name;
  const wave2Exact=exactAuthority && (ADVANCED_SOLIDS.includes(spec.name)||ADVANCED_DRAWING.includes(spec.name)||spec.name==="Make2D"||spec.name==="Export3DM");
  const summary = wave2Exact && lang==="zh-CN" ? t(lang,"feature."+spec.name,t(lang,"feature.drawHint."+spec.name,spec.summary)) : spec !== ordinarySpec ? spec.summary : t(lang, `cmd.${spec.name}`, spec.summary);
  return formatRhinoCommandTooltip(spec,summary);
}

const rhinoToolbarIconSize = (baseline: number) => baseline * 1.25;

// Rhino 9 compact ribbon button: a 20px icon over an 8px label, all
// inside the 34px single-row icon strip. Colours come from CSS.
const ribbonCommandBtnStyle: CSSProperties = {
  display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center",
  gap: 0, minWidth: 36, height: 32, padding: "0 2px",
  flexShrink: 0, whiteSpace: "nowrap",
};

function RibbonCommandButton({
  name,
  onRunCommand,
  language = "en",
  exactAuthority = false,
}: {
  name: string;
  onRunCommand: (cmd: string) => void;
  language?: AppLanguage;
  exactAuthority?: boolean;
}) {
  const spec = findCommandSpec(name, undefined, exactAuthority ? EXACT_RIBBON_CONTEXT : undefined);
  const canonical = spec?.name ?? name;
  const Icon = iconForCommand(canonical);
  return (
    <button
      type="button"
      className="rhino-ribbon-command"
      {...commandCopyTooltipEvents}
      title={tooltipFor(name, language, exactAuthority)}
      aria-label={canonical}
      onClick={(e) => {
        /* Blur: a focused button would swallow Space/Enter as a re-click. */
        e.currentTarget.blur();
        onRunCommand(canonical);
      }}
      style={ribbonCommandBtnStyle}
    >
      <span className="rhino-ribbon-command__icon">
        <Icon size={rhinoToolbarIconSize(16)} strokeWidth={1.6} />
      </span>
      <span className="rhino-ribbon-command__label">
        {(exactAuthority && (ADVANCED_SOLIDS.includes(canonical)||ADVANCED_DRAWING.includes(canonical)) && t(language,"feature.label."+canonical)) || (exactAuthority && language === "zh-CN" && EXACT_SUBOBJECT_LABELS_ZH[canonical]) || shortLabelForCommand(canonical, language)}
      </span>
    </button>
  );
}

export function RhinoTopToolbar(props: RhinoTopToolbarProps): JSX.Element {
  const {
    activeTab,
    exactAuthority = false,
    onTabChange,
    displayMode,
    viewportLayout,
    gumballEnabled,
    onRunCommand,
    onOpenShortcuts,
    onOpenOptions,
    language,
  } = props;
  useRhinoCommandCopy();
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const tr = (key: string, fallback?: string): string => t(lang, key, fallback);

  const [modeMenuOpen, setModeMenuOpen] = useState(false);
  const [modeMenuPos, setModeMenuPos] = useState<{ left: number; top: number; maxHeight: number } | null>(null);
  const modeMenuRef = useRef<HTMLDivElement | null>(null);
  const modeMenuPortalRef = useRef<HTMLDivElement | null>(null);
  const activeModeSpec = DISPLAY_MODES.find((m) => m.mode === displayMode) ?? DISPLAY_MODES[0];
  const ActiveModeIcon = activeModeSpec.icon;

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
    <div className="rhino-top-toolbar rhino-ribbon">
      {/* The profile stays reachable even when the ribbon tabs scroll. */}
      <div className="viewport-profile-row">
      <div
        role="tablist"
        aria-label="Rhino ribbon tabs"
        className="rhino-top-toolbar__tab-strip rhino-ribbon__tab-strip"
        style={{ height: 24, overflowX: "auto", flexWrap: "nowrap" }}
      >
        {RIBBON_TABS.map(({ id, icon: Icon }) => {
          const active = id === activeTab;
          const tabLabel = tr(`ribbon.tab.${id}`, id);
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
              style={{ padding: "2px 8px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
            >
              <span className="rhino-ribbon-tab__icon">
                <Icon size={rhinoToolbarIconSize(11)} strokeWidth={1.7} />
              </span>
              {tabLabel}
            </button>
          );
        })}
        <span style={{ flex: 1 }} />
        <span className="rhino-top-toolbar__actions rhino-ribbon__actions">
          {activeTab !== "Standard" && <>
          <button
            type="button"
            className="rhino-ribbon-btn rhino-ribbon-btn--save"
            title={tr("topbar.saveTitle", "Save project (.tomo3d.json)")}
            aria-label={tr("topbar.save", "Save")}
            onClick={(e) => {
              e.currentTarget.blur();
              onRunCommand("Save");
            }}
            style={{ padding: "2px 7px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
          >
            <Save size={rhinoToolbarIconSize(11)} />
            {tr("topbar.save", "Save")}
          </button>
          <button
            type="button"
            className="rhino-ribbon-btn rhino-ribbon-btn--open"
            title={tr("topbar.openTitle", "Open project (.tomo3d.json)")}
            aria-label={tr("topbar.open", "Open")}
            onClick={(e) => {
              e.currentTarget.blur();
              onRunCommand("Open");
            }}
            style={{ padding: "2px 7px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
          >
            <FolderOpen size={rhinoToolbarIconSize(11)} />
            {tr("topbar.open", "Open")}
          </button>
          </>}
          <button
            type="button"
            className="rhino-ribbon-btn rhino-ribbon-btn--shortcuts"
            title={tr("topbar.shortcutsTitle", "Keyboard shortcuts cheat sheet")}
            onClick={(e) => {
              e.currentTarget.blur();
              onOpenShortcuts();
            }}
            style={{ padding: "2px 7px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
          >
            <Keyboard size={rhinoToolbarIconSize(11)} />
            {tr("topbar.shortcuts", "Shortcuts")}
          </button>
          <button
            type="button"
            className="rhino-ribbon-btn rhino-ribbon-btn--options"
            {...commandCopyTooltipEvents}
            title={tooltipFor("Options", lang)}
            aria-label={tr("topbar.optionsAria", "Rhino Options (Ctrl+,)")}
            onClick={(e) => {
              e.currentTarget.blur();
              if (onOpenOptions) onOpenOptions();
              else onRunCommand("Options");
            }}
            style={{ padding: "2px 7px", fontSize: 11, flexShrink: 0, whiteSpace: "nowrap" }}
          >
            <Settings size={rhinoToolbarIconSize(11)} />
            {tr("topbar.options", "Options")}
          </button>
        </span>
      </div>

      </div>

      {/* 34px single-row icon strip body (total ribbon height ~58px) */}
      <div className="rhino-top-toolbar__body rhino-ribbon__body" style={{ padding: "0 6px", gap: 4, overflowX: "auto" }}>
        {activeTab === "Standard" ? <StandardRibbon lang={lang} run={onRunCommand} /> : RIBBON_GROUPS[activeTab].map((group) => (
          <div
            key={group.label}
            className="rhino-ribbon__group"
            title={tr(`ribbon.group.${group.label.toLowerCase().replace(/[^a-z0-9]/g, "")}`, group.label)}
            style={{ padding: "0 5px" }}
          >
            <div className="rhino-ribbon__group-btns" style={{ gap: 1 }}>
              {(exactAuthority && activeTab === "Solid" && group.label === "Sub-Object"
                ? Array.from(new Set([...group.commands, ...EXACT_SUBOBJECT_COMMANDS,...ADVANCED_SOLIDS])) : exactAuthority && activeTab==="Drafting" && group.label==="Drawing"
                ? [...group.commands,...ADVANCED_DRAWING] : exactAuthority && activeTab === "Curve" && group.label === "Curve Edit"
                ? [...group.commands, ...EXACT_CURVE_COMMANDS] : group.commands).map((name) => (
                <RibbonCommandButton key={name} name={name} onRunCommand={onRunCommand} language={lang} exactAuthority={exactAuthority} />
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
            <button
              type="button"
              className="rhino-ribbon-btn"
              aria-haspopup="menu"
              aria-expanded={modeMenuOpen}
              aria-label={tr("ribbon.displayModeAria", "Display mode")}
              {...commandCopyTooltipEvents}
              title={tooltipFor(activeModeSpec.command, lang)}
              onClick={(e) => {
                e.currentTarget.blur();
                setModeMenuOpen((open) => !open);
              }}
              style={{
                display: "inline-flex", alignItems: "center", gap: 4,
                padding: "2px 7px", fontSize: 10.5, whiteSpace: "nowrap",
              }}
            >
              <ActiveModeIcon size={rhinoToolbarIconSize(16)} />
              {activeModeSpec.command}
              <span aria-hidden="true" style={{ fontSize: 8, opacity: 0.7 }}>▾</span>
            </button>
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
                    <button
                      key={mode}
                      type="button"
                      role="menuitemradio"
                      aria-checked={active}
                      {...commandCopyTooltipEvents}
                      title={tooltipFor(command, lang)}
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
                      <Icon size={rhinoToolbarIconSize(16)} />
                      {command}
                    </button>
                  );
                })}
              </div>,
              document.body,
            )}
          </div>
          <div style={{ display: "flex", gap: 3 }}>
            <div role="group" aria-label={tr("ribbon.viewportLayoutAria", "Viewport layout")} className="rhino-seg rhino-ribbon-seg" style={{ padding: 1 }}>
              <button
                type="button"
                className={`rhino-seg__btn rhino-ribbon-seg__btn${viewportLayout === "single" ? " is-active" : ""}`}
                aria-pressed={viewportLayout === "single"}
                title={tr("ribbon.singleTitle", "Single Perspective viewport [Perspective]")}
                onClick={(e) => {
                  e.currentTarget.blur();
                  onRunCommand("Perspective");
                }}
                style={{ padding: "2px 6px", fontSize: 10.5 }}
              >
                <Monitor size={rhinoToolbarIconSize(11)} />
                {tr("ribbon.single", "Single")}
              </button>
              <button
                type="button"
                className={`rhino-seg__btn rhino-ribbon-seg__btn${viewportLayout === "4view" ? " is-active" : ""}`}
                aria-pressed={viewportLayout === "4view"}
                {...commandCopyTooltipEvents}
                title={tooltipFor("4View", lang)}
                onClick={(e) => {
                  e.currentTarget.blur();
                  onRunCommand("4View");
                }}
                style={{ padding: "2px 6px", fontSize: 10.5 }}
              >
                <LayoutDashboard size={rhinoToolbarIconSize(11)} />
                4View
              </button>
            </div>
            <button
              type="button"
              className={`rhino-gumball-toggle${gumballEnabled ? " is-on" : ""}`}
              aria-pressed={gumballEnabled}
              {...commandCopyTooltipEvents}
              title={`${tooltipFor("Gumball", lang)} — ${gumballEnabled ? tr("ribbon.currentlyOn", "currently on") : tr("ribbon.currentlyOff", "currently off")}`}
              onClick={(e) => {
                e.currentTarget.blur();
                onRunCommand("Gumball");
              }}
              style={{ padding: "2px 7px", fontSize: 10.5, flexShrink: 0, whiteSpace: "nowrap" }}
            >
              <Axis3d size={rhinoToolbarIconSize(11)} />
              {tr("ribbon.gumball", "Gumball")}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}

interface FlyoutState {
  slotId: string;
  top: number;
  left: number;
}

/** Rhino cascading palette density: more tools → more columns. */
function flyoutColumns(count: number): number {
  return count > 16 ? 5 : count > 6 ? 4 : 3;
}

export function RhinoLeftSidebar(props: RhinoLeftSidebarProps): JSX.Element {
  const { activeCommand, onRunCommand, language } = props;
  useRhinoCommandCopy();
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const tr = (key: string, fallback?: string): string => t(lang, key, fallback);
  const activeSpec = activeCommand ? findCommandSpec(activeCommand) : null;
  const activeName = (activeSpec?.name ?? activeCommand ?? "").toLowerCase();

  const [flyout, setFlyout] = useState<FlyoutState | null>(null);
  const slotRefs = useRef<Record<string, HTMLElement | null>>({});
  const flyoutRef = useRef<HTMLDivElement | null>(null);
  const longPressTimer = useRef<number | null>(null);
  const longPressFired = useRef(false);

  const clearLongPress = () => {
    if (longPressTimer.current !== null) {
      window.clearTimeout(longPressTimer.current);
      longPressTimer.current = null;
    }
  };

  useEffect(() => {
    return () => clearLongPress();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, []);

  const openFlyout = (slot: SidebarSlot, anchor: HTMLElement | null) => {
    const rect = anchor?.getBoundingClientRect();
    const vw = window.innerWidth || 1280;
    const vh = window.innerHeight || 800;
    const count = slot.subcommands.length;
    const cols = flyoutColumns(count);
    const width = cols * 66 + 16;
    // Height = title bar (~24px) + ceil(n/cols) rows of ~38px tiles, capped by
    // the same maxHeight the panel uses, so `top` can be clamped to stay on screen.
    const rows = Math.max(1, Math.ceil(count / cols));
    const gridCap = Math.min(vh * 0.68, 420);
    const estH = Math.min(rows * 38, gridCap) + 26;
    const left = rect ? Math.min(rect.right + 4, Math.max(8, vw - width - 8)) : 60;
    const top = rect ? Math.min(Math.max(8, rect.top), Math.max(8, vh - estH - 8)) : 8;
    setFlyout({ slotId: slot.id, top, left });
  };

  const closeFlyout = () => setFlyout(null);

  const runSlotCommand = (cmd: string) => {
    const canonical = findCommandSpec(cmd)?.name ?? cmd;
    closeFlyout();
    onRunCommand(canonical);
  };

  // Flyout closes on sub-command click (runSlotCommand), click-outside, or Esc.
  useEffect(() => {
    if (!flyout) return;
    const onPointerDown = (e: PointerEvent) => {
      const target = e.target as Node | null;
      if (!target) return;
      if (flyoutRef.current?.contains(target)) return;
      for (const el of Object.values(slotRefs.current)) {
        if (el?.contains(target)) return;
      }
      setFlyout(null);
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") setFlyout(null);
    };
    document.addEventListener("pointerdown", onPointerDown, true);
    document.addEventListener("keydown", onKey, true);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown, true);
      document.removeEventListener("keydown", onKey, true);
    };
  }, [flyout]);

  const openSlot = flyout ? (SIDEBAR_SLOTS.find((s) => s.id === flyout.slotId) ?? null) : null;

  const cornerBtnStyle: CSSProperties = {
    position: "absolute", right: 0, bottom: 0, width: 9, height: 9, display: "grid",
    placeItems: "center", padding: 0, border: "none", background: "transparent",
    color: "#9fb0c3", cursor: "pointer", fontSize: 6, lineHeight: 1, zIndex: 2,
  };

  return (
    <nav aria-label={tr("sidebar.aria", "Rhino tool palette")} className="rhino-left-sidebar">
      <div className="rhino-left-sidebar__header">
        <MousePointer2 size={rhinoToolbarIconSize(11)} />
        <span>{tr("sidebar.title", "Tools")}</span>
      </div>
      {/* Two-column palette; cell widths leave space for the flyout cue. */}
      <div className="rhino-left-sidebar__grid">
        {SIDEBAR_SLOTS.map((slot) => {
          const Icon = slot.icon;
          const label = tr(slot.labelKey, slot.fallback);
          const isActive =
            activeName !== "" &&
            (activeName === slot.primary.toLowerCase() ||
              slot.subcommands.some((c) => c.toLowerCase() === activeName));
          const isOpen = flyout?.slotId === slot.id;
          const flyoutTitle = `${label} — ${tr("sidebar.openFlyout", "open flyout")}`;
          return (
            <div
              key={slot.id}
              ref={(el) => {
                slotRefs.current[slot.id] = el;
              }}
              data-slot-id={slot.id}
              className="rhino-left-sidebar__slot"
              onContextMenu={(e) => {
                e.preventDefault();
                openFlyout(slot, slotRefs.current[slot.id]);
              }}
            >
              <button
                type="button"
                className={`rhino-sidebar-btn${isActive ? " is-active" : ""}`}
                aria-pressed={isActive}
                aria-label={label}
                aria-haspopup="menu"
                aria-expanded={isOpen}
                {...commandCopyTooltipEvents}
                title={tooltipFor(slot.primary, lang)}
                onPointerDown={(e) => {
                  if (e.button !== 0) return;
                  longPressFired.current = false;
                  clearLongPress();
                  const anchor = slotRefs.current[slot.id];
                  longPressTimer.current = window.setTimeout(() => {
                    longPressFired.current = true;
                    openFlyout(slot, anchor);
                  }, 300);
                }}
                onPointerUp={clearLongPress}
                onPointerLeave={clearLongPress}
                onPointerCancel={clearLongPress}
                onClick={(e) => {
                  e.currentTarget.blur();
                  if (longPressFired.current) {
                    longPressFired.current = false;
                    return;
                  }
                  if (slot.primary === "Box" && props.onRunPrimaryBox) { closeFlyout(); props.onRunPrimaryBox(); return; }
                  runSlotCommand(slot.primary);
                }}
              >
                <span className="rhino-sidebar-btn__icon">
                  <Icon size={rhinoToolbarIconSize(16)} strokeWidth={1.6} />
                </span>
                {/* Icon-only palette cells; label stays in the DOM and
                    is the button's aria-label / tooltip above. */}
                <span className="rhino-sidebar-btn__label">{label}</span>
              </button>
              <button
                type="button"
                aria-label={flyoutTitle}
                title={flyoutTitle}
                aria-haspopup="menu"
                aria-expanded={isOpen}
                style={cornerBtnStyle}
                onClick={(e) => {
                  e.currentTarget.blur();
                  e.stopPropagation();
                  if (isOpen) closeFlyout();
                  else openFlyout(slot, slotRefs.current[slot.id]);
                }}
                onContextMenu={(e) => {
                  e.preventDefault();
                  e.stopPropagation();
                  openFlyout(slot, slotRefs.current[slot.id]);
                }}
              >
                ◢
              </button>
            </div>
          );
        })}
      </div>

      {openSlot && flyout && (() => {
        const count = openSlot.subcommands.length;
        const cols = flyoutColumns(count);
        const slotTitle = tr(openSlot.labelKey, openSlot.fallback);
        return (
          <div
            ref={flyoutRef}
            role="menu"
            aria-label={slotTitle}
            className="rhino-flyout-panel rhino-sidebar-flyout"
            style={{ top: flyout.top, left: flyout.left, width: cols * 66 + 16 }}
          >
            <div className="rhino-flyout-panel__title-bar">
              <span className="rhino-flyout-panel__title">
                {slotTitle} · {openSlot.primary} ({count})
              </span>
              <button
                type="button"
                className="rhino-flyout-panel__close"
                aria-label={tr("common.close", "Close")}
                title={tr("common.close", "Close")}
                onClick={(e) => {
                  e.currentTarget.blur();
                  closeFlyout();
                }}
              >
                <X size={rhinoToolbarIconSize(12)} />
              </button>
            </div>
            <div
              className="rhino-flyout-panel__grid"
              style={{
                display: "grid",
                gridTemplateColumns: `repeat(${cols}, minmax(66px, 1fr))`,
                gap: 3,
                maxHeight: "min(68vh, 420px)",
                overflowY: "auto",
              }}
            >
              {openSlot.subcommands.map((cmd) => {
                const spec = findCommandSpec(cmd);
                const canonical = spec?.name ?? cmd;
                const SubIcon = iconForCommand(canonical);
                const isActive = activeName !== "" && activeName === canonical.toLowerCase();
                return (
                  <button
                    key={cmd}
                    type="button"
                    role="menuitem"
                    className={`rhino-flyout-cell${isActive ? " is-active" : ""}`}
                    {...commandCopyTooltipEvents}
                    title={tooltipFor(canonical, lang)}
                    onClick={(e) => {
                      e.currentTarget.blur();
                      runSlotCommand(canonical);
                    }}
                  >
                    <span className="rhino-flyout-cell__icon">
                      <SubIcon size={rhinoToolbarIconSize(15)} strokeWidth={1.65} />
                    </span>
                    <span className="rhino-flyout-cell__label" style={{ fontSize: 9.5 }}>
                      {shortLabelForCommand(cmd, lang)}
                    </span>
                  </button>
                );
              })}
            </div>
          </div>
        );
      })()}
    </nav>
  );
}
