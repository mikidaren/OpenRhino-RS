import { useEffect, useId, useRef, useState } from "react";
import { Plus, Settings } from "lucide-react";
import type { AppLanguage } from "../i18n";
import {
  DEFAULT_RHINO_RIGHT_PANELS, PANEL_RAIL_ORDER, RHINO_RAIL_PREFERENCES, RHINO_RIGHT_PANELS, TOMO_RIGHT_EXTENSIONS,
  type RhinoRightPanelId, type RhinoRightPanelPorts,
} from "./rhinoRightPanelRegistry";
import { RhinoCommandTooltip } from "./RhinoCommandTooltip";
import { toolIconHelp } from "../rhino/toolIconHelp";
import { RhinoPanelIcon } from "./RhinoPanelIcons";
import "./RhinoRightPanelRail.css";
import { ProductFeedback } from "./ProductFeedback";

const entries = [...RHINO_RIGHT_PANELS, ...TOMO_RIGHT_EXTENSIONS];
const validIds = new Set<string>(entries.map(([id]) => id));
const railOrder = [...new Set<RhinoRightPanelId>([...PANEL_RAIL_ORDER, ...entries.map(([id]) => id)])];
type State = { compact: boolean; enabled: RhinoRightPanelId[]; tomoaiAdded?:boolean };
const defaults = (): State => ({ compact: false, enabled: [...DEFAULT_RHINO_RIGHT_PANELS], tomoaiAdded:true });
const MICRO_ZH: Partial<Record<RhinoRightPanelId, string>> = {
  BoxEdit: "方块",
  LayerStateManager: "状态",
  TomoAI: "AI",
  BlueprintParameters: "蓝图",
  QuantityTakeoff: "算量",
  PluginExtensions: "插件",
  KineticTimeline: "动态",
};

function readPreferences(): State {
  try {
    const raw = localStorage.getItem(RHINO_RAIL_PREFERENCES);
    if (raw) {
      const value = JSON.parse(raw) as Partial<State> | null;
      if (value && Array.isArray(value.enabled)) return {
        compact: value.compact === true,
        enabled: [...new Set([...value.enabled.filter(id => typeof id === "string" && validIds.has(id)),...(value.tomoaiAdded?[]:["TomoAI" as const])])], tomoaiAdded:true,
      };
    }
  } catch { /* Storage may be unavailable. */ }
  return defaults();
}

export function rhinoRailPanelInitiallyEnabled(id: RhinoRightPanelId) {
  return readPreferences().enabled.includes(id);
}

export interface RhinoRightPanelRailProps {
  language: AppLanguage;
  enabledPanels: RhinoRightPanelPorts;
  activePanel?: RhinoRightPanelId;
  extraActivePanels?: readonly RhinoRightPanelId[];
  onClosePanel?: () => void;
  onDisablePanel?: (id: RhinoRightPanelId) => void;
  onPlannedPanel?: (message: string) => void;
}

export function RhinoRightPanelRail({ language, enabledPanels, activePanel, extraActivePanels, onClosePanel, onDisablePanel, onPlannedPanel }: RhinoRightPanelRailProps) {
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
    const wasEnabled = settings.enabled.includes(id);
    if (wasEnabled) {
      if (activePanel === id) onClosePanel?.();
      onDisablePanel?.(id);
    }
    setSettings(prev => ({ ...prev, enabled: prev.enabled.includes(id) ? prev.enabled.filter(x => x !== id) : [...prev.enabled, id] }));
  }

  const listRows = (items: readonly (typeof entries)[number][]) => items.map(([id, chinese, english]) => {
    const label = zh ? chinese : english;
    const available = Boolean(enabledPanels[id]);
    return <RhinoCommandTooltip key={id} command={label} language={language} planned={!available} description={toolIconHelp(id)?.[zh ? 1 : 0]}><button type="button" data-panel-option={id} role="checkbox"
      aria-checked={available && settings.enabled.includes(id)} aria-disabled={!available || undefined}
      title={available ? label : label + (zh ? "（规划中）" : " (Planned)")}
      onClick={(e) => { toggle(id, label); if (e.detail !== 0) e.currentTarget.blur(); }}>
      <span aria-hidden="true">{available && settings.enabled.includes(id) ? "☑" : "☐"}</span>
      <RhinoPanelIcon id={id} size={16} className="rhino9-panel-rail__option-icon" />{label}
    </button></RhinoCommandTooltip>;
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
        const isActive = activePanel === id || Boolean(extraActivePanels?.includes(id));
        if (!open || (!settings.enabled.includes(id) && !isActive)) return null;
        const entry = entries.find(item => item[0] === id)!;
        const label = entry[zh ? 1 : 2];
        const micro = zh ? (MICRO_ZH[id] ?? label.slice(0, 2)) : label.slice(0, 2);
        return <RhinoCommandTooltip key={id} command={label} language={language} description={toolIconHelp(id)?.[zh ? 1 : 0]}><button type="button" data-panel={id} className={isActive ? "is-active" : ""}
          aria-label={id === "Properties" ? (zh ? "打开属性" : "Open Properties") :
            id === "Layers" ? (zh ? "打开图层" : "Open Layers") : label} title={label}
          aria-pressed={isActive} onClick={(e) => {
            if (activePanel === id && onClosePanel) onClosePanel(); else open();
            setCustomize(false);
            if (e.detail !== 0) e.currentTarget.blur();
          }}>
          <RhinoPanelIcon id={id} size={22} />{!settings.compact && <span aria-hidden="true">{micro}</span>}
        </button></RhinoCommandTooltip>;
      })}
    </div>
    <div className="rhino9-panel-rail__tools">
      <RhinoCommandTooltip command={zh ? "自定义面板" : "Customize panels"} language={language} description={zh ? "选择右侧工具栏中显示的面板。" : "Choose which panels are shown in the right-hand rail."}><button ref={plus} type="button" aria-label={zh ? "自定义面板" : "Customize panels"}
        aria-expanded={customize} aria-controls={popoverId} onClick={(e) => { setCustomize(value => !value); if (e.detail !== 0) e.currentTarget.blur(); }}>
        <Plus aria-hidden="true" />
      </button></RhinoCommandTooltip>
      <RhinoCommandTooltip command={zh ? "纯图标模式" : "Icon-only mode"} language={language} description={zh ? "切换面板图标的简洁显示。" : "Toggle compact icon-only presentation of the panel rail."}><button type="button" aria-label={zh ? "纯图标模式" : "Icon-only mode"} aria-pressed={settings.compact}
        onClick={(e) => { setSettings(prev => ({ ...prev, compact: !prev.compact })); if (e.detail !== 0) e.currentTarget.blur(); }}>
        <Settings aria-hidden="true" />
      </button></RhinoCommandTooltip>
      <ProductFeedback language={language} compact={settings.compact}/>
    </div>
    {customize && <div className="rhino9-panel-rail__popover" id={popoverId}
      aria-label={zh ? "自定义面板" : "Customize panels"}>
      <section aria-label={zh ? "Rhino 9 面板" : "Rhino 9 panels"}>{listRows(RHINO_RIGHT_PANELS)}</section>
      <section aria-label={zh ? "TOMO3D 扩展面板" : "TOMO3D extensions"}>
        <h3>{zh ? "TOMO3D 扩展面板" : "TOMO3D extensions"}</h3>{listRows(TOMO_RIGHT_EXTENSIONS)}
      </section>
      <button type="button" onClick={(e) => {
        if (activePanel && !DEFAULT_RHINO_RIGHT_PANELS.some(id => id === activePanel)) enabledPanels.Layers?.();
        setSettings(defaults());
        if (e.detail !== 0) e.currentTarget.blur();
      }}>{zh ? "恢复默认面板" : "Restore default panels"}</button>
    </div>}
  </nav>;
}
