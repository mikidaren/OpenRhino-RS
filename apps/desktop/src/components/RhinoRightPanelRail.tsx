import { useEffect, useId, useRef, useState } from "react";
import { Box, Layers, Lightbulb, PanelRight, Plus, Settings, Sun } from "lucide-react";
import type { AppLanguage } from "../i18n";
import {
  DEFAULT_RHINO_RIGHT_PANELS, PANEL_RAIL_ORDER, RHINO_RAIL_PREFERENCES, RHINO_RIGHT_PANELS, TOMO_RIGHT_EXTENSIONS,
  type RhinoRightPanelId, type RhinoRightPanelPorts,
} from "./rhinoRightPanelRegistry";
import "./RhinoRightPanelRail.css";

const entries = [...RHINO_RIGHT_PANELS, ...TOMO_RIGHT_EXTENSIONS];
const validIds = new Set<string>(entries.map(([id]) => id));
const railOrder = [...new Set<RhinoRightPanelId>([...PANEL_RAIL_ORDER, ...entries.map(([id]) => id)])];
type State = { compact: boolean; enabled: RhinoRightPanelId[] };
const defaults = (): State => ({ compact: false, enabled: [...DEFAULT_RHINO_RIGHT_PANELS] });

function readPreferences(): State {
  try {
    const raw = localStorage.getItem(RHINO_RAIL_PREFERENCES);
    if (raw) {
      const value = JSON.parse(raw) as Partial<State> | null;
      if (value && Array.isArray(value.enabled)) return {
        compact: value.compact === true,
        enabled: [...new Set(value.enabled.filter(id => typeof id === "string" && validIds.has(id)))],
      };
    }
  } catch { /* Storage may be unavailable. */ }
  return defaults();
}

export function rhinoRailPanelInitiallyEnabled(id: RhinoRightPanelId) {
  return readPreferences().enabled.includes(id);
}

function RailIcon({ id }: { id: RhinoRightPanelId }) {
  if (id === "Properties") return <svg viewBox="0 0 24 24" fill="none" strokeWidth="3" aria-hidden="true">
    <path d="M4 12a8 8 0 0 1 8-8" stroke="#ed686c" /><path d="M12 4a8 8 0 0 1 8 8" stroke="#ffd365" />
    <path d="M20 12a8 8 0 0 1-8 8" stroke="#69d98d" /><path d="M12 20a8 8 0 0 1-8-8" stroke="#65b8f5" />
  </svg>;
  if (id === "Layers") return <svg viewBox="0 0 24 24" fill="none" strokeWidth="2" aria-hidden="true">
    <path d="M2 14l10 6 10-6" stroke="#64b6f6" /><path d="M2 10l10 6 10-6" stroke="#74d795" />
    <path d="M12 3l10 5-10 5L2 8z" stroke="#ff7478" />
  </svg>;
  if (id === "Materials") return <svg viewBox="0 0 24 24" aria-hidden="true">
    <circle cx="15" cy="15" r="6" fill="none" stroke="#ff9d43" strokeWidth="2"/>
    <path d="M3 4l5-2 6 12-5 2z" fill="#eaf1fc"/><path d="M9 16l5-2 1 2-5 2z" fill="#9caec8"/>
  </svg>;
  if (id === "Sun") return <Sun color="#ffae54" aria-hidden="true" />;
  if (id === "BoxEdit") return <Box color="#69d98d" aria-hidden="true" />;
  if (id === "Help") return <svg viewBox="0 0 24 24" aria-hidden="true">
    <rect x="2" y="2" width="20" height="20" rx="4" fill="#4c91e9" />
    <path d="M9 9a3.2 3.2 0 1 1 4.4 2.9c-1 .4-1.4 1-1.4 2.2M12 17v.1"
      fill="none" stroke="white" strokeWidth="2.3" strokeLinecap="round" />
  </svg>;
  if (id === "Lights") return <Lightbulb color="#ffda73" aria-hidden="true" />;
  return id === "LayerStateManager" ? <Layers aria-hidden="true" /> : <PanelRight aria-hidden="true" />;
}

export interface RhinoRightPanelRailProps {
  language: AppLanguage;
  enabledPanels: RhinoRightPanelPorts;
  activePanel?: RhinoRightPanelId;
  onClosePanel?: () => void;
  onPlannedPanel?: (message: string) => void;
}

export function RhinoRightPanelRail({ language, enabledPanels, activePanel, onClosePanel, onPlannedPanel }: RhinoRightPanelRailProps) {
  const zh = language === "zh-CN";
  const [settings, setSettings] = useState(readPreferences);
  const [customize, setCustomize] = useState(false);
  const popoverId = useId(), rail = useRef<HTMLElement>(null), plus = useRef<HTMLButtonElement>(null);
  const activeSupported = activePanel && enabledPanels[activePanel] ? activePanel : undefined;
  useEffect(() => {
    if (activeSupported) setSettings(prev => prev.enabled.includes(activeSupported) ? prev :
      { ...prev, enabled: [...prev.enabled, activeSupported] });
  }, [activeSupported]);
  useEffect(() => {
    try { localStorage.setItem(RHINO_RAIL_PREFERENCES, JSON.stringify(settings)); } catch { /* Optional. */ }
  }, [settings]);
  useEffect(() => {
    if (!customize) return;
    const exit = (event: PointerEvent) => {
      if (event.target instanceof Node && !rail.current?.contains(event.target)) setCustomize(false);
    };
    document.addEventListener("pointerdown", exit, true);
    return () => document.removeEventListener("pointerdown", exit, true);
  }, [customize]);

  function toggle(id: RhinoRightPanelId, label: string) {
    if (!enabledPanels[id]) {
      onPlannedPanel?.(zh ? `${label}：规划中，当前版本暂未启用。` : `${label}: This planned panel is not yet available.`);
      return;
    }
    if (activePanel === id && settings.enabled.includes(id)) onClosePanel?.();
    setSettings(prev => ({ ...prev, enabled: prev.enabled.includes(id) ? prev.enabled.filter(x => x !== id) : [...prev.enabled, id] }));
  }

  const listRows = (items: readonly (typeof entries)[number][]) => items.map(([id, chinese, english]) => {
    const label = zh ? chinese : english;
    const available = Boolean(enabledPanels[id]);
    return <button type="button" key={id} data-panel-option={id} role="checkbox"
      aria-checked={available && settings.enabled.includes(id)} aria-disabled={!available || undefined}
      title={available ? label : label + (zh ? "（规划中）" : " (Planned)")}
      onClick={() => toggle(id, label)}>
      <span aria-hidden="true">{available && settings.enabled.includes(id) ? "☑" : "☐"}</span>{label}
    </button>;
  });

  return <nav ref={rail} className="right-rail rhino9-panel-rail" data-compact={settings.compact}
    aria-label={zh ? "右侧面板栏" : "Right panel rail"}
    onKeyDown={event => {
      if (event.key === "Escape" && customize) {
        event.stopPropagation(); setCustomize(false); plus.current?.focus();
      } else if (!event.ctrlKey && !event.altKey && !event.metaKey &&
        (event.key === "Enter" || event.key === " " || event.key === "Tab")) event.stopPropagation();
    }}>
    <div className="rhino9-panel-rail__icons">
      {railOrder.map(id => {
        const open = enabledPanels[id];
        if (!open || !settings.enabled.includes(id)) return null;
        const entry = entries.find(item => item[0] === id)!;
        const label = entry[zh ? 1 : 2];
        const micro = id === "BoxEdit" && zh ? "方块" : label.slice(0, 2);
        return <button type="button" key={id} data-panel={id} className={activePanel === id ? "is-active" : ""}
          aria-label={id === "Properties" ? (zh ? "打开属性" : "Open Properties") :
            id === "Layers" ? (zh ? "打开图层" : "Open Layers") : label} title={label}
          aria-pressed={activePanel === id} onClick={() => {
            if (activePanel === id && onClosePanel) onClosePanel(); else open();
            setCustomize(false);
          }}>
          <RailIcon id={id} />{!settings.compact && <span aria-hidden="true">{micro}</span>}
        </button>;
      })}
    </div>
    <div className="rhino9-panel-rail__tools">
      <button ref={plus} type="button" aria-label={zh ? "自定义面板" : "Customize panels"}
        aria-expanded={customize} aria-controls={popoverId} onClick={() => setCustomize(value => !value)}>
        <Plus aria-hidden="true" />
      </button>
      <button type="button" aria-label={zh ? "纯图标模式" : "Icon-only mode"} aria-pressed={settings.compact}
        onClick={() => setSettings(prev => ({ ...prev, compact: !prev.compact }))}>
        <Settings aria-hidden="true" />
      </button>
    </div>
    {customize && <div className="rhino9-panel-rail__popover" id={popoverId}
      aria-label={zh ? "自定义面板" : "Customize panels"}>
      <section aria-label={zh ? "Rhino 9 面板" : "Rhino 9 panels"}>{listRows(RHINO_RIGHT_PANELS)}</section>
      <section aria-label={zh ? "TOMO3D 扩展面板" : "TOMO3D extensions"}>
        <h3>{zh ? "TOMO3D 扩展面板" : "TOMO3D extensions"}</h3>{listRows(TOMO_RIGHT_EXTENSIONS)}
      </section>
      <button type="button" onClick={() => {
        if (activePanel && !DEFAULT_RHINO_RIGHT_PANELS.some(id => id === activePanel)) enabledPanels.Layers?.();
        setSettings(defaults());
      }}>{zh ? "恢复默认面板" : "Restore default panels"}</button>
    </div>}
  </nav>;
}
