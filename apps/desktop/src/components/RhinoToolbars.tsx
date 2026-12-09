import { useEffect, useRef, useState } from "react";
import type { CSSProperties } from "react";
import {
  Axis3d,
  Keyboard,
  LayoutDashboard,
  Monitor,
  MousePointer2,
  Settings,
  SquareDashed,
} from "lucide-react";
import type { DisplayMode, ViewportLayout } from "../types/blueprint";
import { findCommandSpec } from "../rhino/commands";
import {
  DISPLAY_MODES,
  RIBBON_GROUPS,
  RIBBON_TABS,
  SIDEBAR_SLOTS,
  iconForCommand,
} from "../rhino/toolbarConfig";
import type { RibbonTabId, SidebarSlot } from "../rhino/toolbarConfig";
import { t } from "../i18n/index";
import type { AppLanguage } from "../i18n/index";

export type { RibbonTabId };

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
  language?: AppLanguage;
}

export interface RhinoLeftSidebarProps {
  activeCommand: string | null;
  onRunCommand: (cmd: string) => void;
  language?: AppLanguage;
}

function tooltipFor(name: string, lang: AppLanguage = "en"): string {
  const spec = findCommandSpec(name);
  if (!spec) return name;
  const aliasHint = spec.aliases.length > 0 ? ` [${spec.aliases.join("] [")}]` : "";
  const shortcutHint = spec.shortcut ? ` (${spec.shortcut})` : "";
  const summary = t(lang, `cmd.${spec.name}`, spec.summary);
  return `${spec.name}${aliasHint}${shortcutHint} — ${summary}`;
}

// Compact 36px ribbon-button geometry (Rhino 9 strip); colours come from CSS.
const ribbonCommandBtnStyle: CSSProperties = {
  display: "flex", flexDirection: "column", alignItems: "center", justifyContent: "center",
  gap: 1, minWidth: 44, height: 46, padding: "3px 3px 2px",
};

function RibbonCommandButton({
  name,
  onRunCommand,
  language = "en",
}: {
  name: string;
  onRunCommand: (cmd: string) => void;
  language?: AppLanguage;
}) {
  const spec = findCommandSpec(name);
  const canonical = spec?.name ?? name;
  const Icon = iconForCommand(canonical);
  return (
    <button
      type="button"
      className="rhino-ribbon-command"
      title={tooltipFor(name, language)}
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
    language,
  } = props;
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const tr = (key: string, fallback?: string): string => t(lang, key, fallback);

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
          const tabLabel = tr(`ribbon.tab.${id}`, id);
          return (
            <button
              key={id}
              type="button"
              role="tab"
              aria-selected={active}
              className={`rhino-ribbon-tab${active ? " is-active" : ""}`}
              title={`${tabLabel} ${tr("ribbon.tabTitleSuffix", "tab")}`}
              onClick={() => onTabChange(id)}
              style={{ padding: "4px 10px", fontSize: 11.5 }}
            >
              <span className="rhino-ribbon-tab__icon">
                <Icon size={12} strokeWidth={1.8} />
              </span>
              {tabLabel}
            </button>
          );
        })}
        <span style={{ flex: 1 }} />
        <span className="rhino-top-toolbar__actions rhino-ribbon__actions">
          <button
            type="button"
            className="rhino-ribbon-btn rhino-ribbon-btn--freecad"
            title={tr("topbar.freecadBridgeTitle", "Open the FreeCAD Live Bridge")}
            onClick={onOpenFreeCad}
            style={{ padding: "4px 9px", fontSize: 11 }}
          >
            <SquareDashed size={12} />
            {tr("topbar.freecadBridge", "FreeCAD Bridge")}
          </button>
          <button
            type="button"
            className="rhino-ribbon-btn rhino-ribbon-btn--shortcuts"
            title={tr("topbar.shortcutsTitle", "Keyboard shortcuts cheat sheet")}
            onClick={onOpenShortcuts}
            style={{ padding: "4px 9px", fontSize: 11 }}
          >
            <Keyboard size={12} />
            {tr("topbar.shortcuts", "Shortcuts")}
          </button>
          <button
            type="button"
            className="rhino-ribbon-btn rhino-ribbon-btn--options"
            title={tooltipFor("Options", lang)}
            aria-label={tr("topbar.optionsAria", "Rhino Options (Ctrl+,)")}
            onClick={() => {
              if (onOpenOptions) onOpenOptions();
              else onRunCommand("Options");
            }}
            style={{ padding: "4px 9px", fontSize: 11 }}
          >
            <Settings size={12} />
            {tr("topbar.options", "Options")}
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
                <RibbonCommandButton key={name} name={name} onRunCommand={onRunCommand} language={lang} />
              ))}
            </div>
            <div className="rhino-ribbon__group-label" style={{ paddingTop: 1, fontSize: 8.5 }}>
              {tr(`ribbon.group.${group.label.toLowerCase().replace(/[^a-z0-9]/g, "")}`, group.label)}
            </div>
          </div>
        ))}

        <span style={{ flex: 1, minWidth: 8 }} />

        {/* Display mode + layout + gumball quick controls */}
        <div className="rhino-top-toolbar__quick-controls rhino-ribbon__quick-controls" style={{ gap: 3 }}>
          <div role="group" aria-label={tr("ribbon.displayModeAria", "Display mode")} className="rhino-seg rhino-ribbon-seg" style={{ padding: 2 }}>
            {DISPLAY_MODES.map(({ mode, command, icon: Icon }) => (
              <button
                key={mode}
                type="button"
                className={`rhino-seg__btn rhino-ribbon-seg__btn${displayMode === mode ? " is-active" : ""}`}
                aria-pressed={displayMode === mode}
                title={tooltipFor(command, lang)}
                onClick={() => onRunCommand(command)}
                style={{ padding: "3px 6px", fontSize: 10.5 }}
              >
                <Icon size={11} />
                {command}
              </button>
            ))}
          </div>
          <div style={{ display: "flex", gap: 4 }}>
            <div role="group" aria-label={tr("ribbon.viewportLayoutAria", "Viewport layout")} className="rhino-seg rhino-ribbon-seg" style={{ padding: 2 }}>
              <button
                type="button"
                className={`rhino-seg__btn rhino-ribbon-seg__btn${viewportLayout === "single" ? " is-active" : ""}`}
                aria-pressed={viewportLayout === "single"}
                title={tr("ribbon.singleTitle", "Single Perspective viewport [Perspective]")}
                onClick={() => onRunCommand("Perspective")}
                style={{ padding: "3px 7px", fontSize: 10.5 }}
              >
                <Monitor size={11} />
                {tr("ribbon.single", "Single")}
              </button>
              <button
                type="button"
                className={`rhino-seg__btn rhino-ribbon-seg__btn${viewportLayout === "4view" ? " is-active" : ""}`}
                aria-pressed={viewportLayout === "4view"}
                title={tooltipFor("4View", lang)}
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
              title={`${tooltipFor("Gumball", lang)} — ${gumballEnabled ? tr("ribbon.currentlyOn", "currently on") : tr("ribbon.currentlyOff", "currently off")}`}
              onClick={() => onRunCommand("Gumball")}
              style={{ padding: "3px 8px", fontSize: 10.5 }}
            >
              <Axis3d size={11} />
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

export function RhinoLeftSidebar(props: RhinoLeftSidebarProps): JSX.Element {
  const { activeCommand, onRunCommand, language } = props;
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
    const estH = slot.subcommands.length * 36 + 52;
    const left = rect ? Math.min(rect.right + 6, Math.max(8, vw - 248)) : 132;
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
    position: "absolute", right: 1, bottom: 1, width: 16, height: 16, display: "grid",
    placeItems: "center", padding: 0, border: "none", background: "transparent",
    color: "#9fb0c3", cursor: "pointer", fontSize: 8, lineHeight: 1, zIndex: 2,
  };

  return (
    <nav aria-label={tr("sidebar.aria", "Rhino tool palette")} className="rhino-left-sidebar">
      <div className="rhino-left-sidebar__header">
        <MousePointer2 size={12} />
        {tr("sidebar.title", "Tools")}
      </div>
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
              style={{ position: "relative" }}
              onContextMenu={(e) => {
                e.preventDefault();
                openFlyout(slot, slotRefs.current[slot.id]);
              }}
            >
              <button
                type="button"
                className={`rhino-sidebar-btn${isActive ? " is-active" : ""}`}
                aria-pressed={isActive}
                aria-haspopup="menu"
                aria-expanded={isOpen}
                title={tooltipFor(slot.primary, lang)}
                style={{ width: "100%", height: "100%" }}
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
                onClick={() => {
                  if (longPressFired.current) {
                    longPressFired.current = false;
                    return;
                  }
                  runSlotCommand(slot.primary);
                }}
              >
                <span className="rhino-sidebar-btn__icon">
                  <Icon size={17} strokeWidth={1.6} />
                </span>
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

      {openSlot && flyout && (
        <div
          ref={flyoutRef}
          role="menu"
          aria-label={tr(openSlot.labelKey, openSlot.fallback)}
          style={{
            position: "fixed", top: flyout.top, left: flyout.left, zIndex: 80, minWidth: 210,
            maxWidth: 240, padding: 6, borderRadius: 8, border: "1px solid rgba(255,255,255,0.16)",
            background: "#1d232d", boxShadow: "0 14px 36px rgba(0,0,0,0.5)", color: "#d7dee8",
          }}
        >
          <div style={{ padding: "2px 6px 6px", fontSize: 11, fontWeight: 700, color: "#8fa0b5" }}>
            {tr(openSlot.labelKey, openSlot.fallback)} · {openSlot.primary}
          </div>
          {openSlot.subcommands.map((cmd) => {
            const spec = findCommandSpec(cmd);
            const canonical = spec?.name ?? cmd;
            const Icon = iconForCommand(canonical);
            const isActive = activeName !== "" && activeName === canonical.toLowerCase();
            return (
              <button
                key={cmd}
                type="button"
                role="menuitem"
                title={tooltipFor(canonical, lang)}
                onClick={() => runSlotCommand(canonical)}
                style={{
                  display: "flex", alignItems: "center", gap: 8, width: "100%", textAlign: "left",
                  padding: "6px 8px", borderRadius: 6, border: "none",
                  background: isActive ? "#24304a" : "transparent", color: "#d7dee8",
                  cursor: "pointer", fontSize: 12,
                }}
              >
                <Icon size={15} strokeWidth={1.6} />
                <span style={{ fontWeight: 600 }}>{canonical}</span>
                <span style={{ marginLeft: "auto", color: "#8fa0b5", fontSize: 11 }}>
                  {t(lang, `cmd.${canonical}`, spec?.summary ?? canonical)}
                </span>
              </button>
            );
          })}
        </div>
      )}
    </nav>
  );
}
