import { useEffect, useLayoutEffect, useRef, useState } from "react";
import type { CSSProperties, PointerEvent } from "react";
import { createPortal } from "react-dom";
import { SUPER_LINE } from "../rhino/sketchSuperLine";
import { Pencil, CircleDot, Waypoints, GripHorizontal, MousePointer2, PanelTop, X } from "lucide-react";
import { t, type AppLanguage } from "../i18n/index";
import { findCommandSpec } from "../rhino/commands";
import { dispatchLeftToolbarItem, leftToolbarCommand } from "../rhino/leftToolbarDispatch";
import type { LeftToolbarGroup, LeftToolbarItem } from "../rhino/leftToolbarCatalogTypes";
import { RhinoLeftToolGlyph } from "./RhinoLeftToolGlyph";
import { toolIconHelp } from "../rhino/toolIconHelp";
import { RhinoCommandTooltip } from "./RhinoCommandTooltip";
import { RhinoCommandHint } from "./RhinoCommandHint";
import "./RhinoLeftPalette.css";

export interface RhinoLeftPaletteProps {
  groups: readonly LeftToolbarGroup[];
  activeCommand: string | null;
  onRunCommand: (command: string) => void;
  onRunPrimaryBox?: () => void;
  onNotice?: (message: string) => void;
  language?: AppLanguage;
}

type Point = { x: number; y: number };
type Panel = Point & { group: string; detached: boolean };
type Drag = { id: number; group: string; origin: Point; pointer: Point };

const distance = (a: Point, b: Point) => Math.hypot(a.x - b.x, a.y - b.y);
const eventPoint = (e: Pick<MouseEvent, "clientX" | "clientY">): Point => ({ x: e.clientX, y: e.clientY });
const clamp = (v: number, size: number, limit: number) => Math.max(8, Math.min(v, limit - size - 8));
function clampPanel(point: Point, rect?: DOMRect): Point {
  return { x: clamp(point.x, rect?.width ?? 0, window.innerWidth), y: clamp(point.y, rect?.height ?? 0, window.innerHeight) };
}

export function RhinoLeftPalette({ groups, activeCommand, onRunCommand, onRunPrimaryBox, onNotice, language }: RhinoLeftPaletteProps) {
  const lang: AppLanguage = language === "zh-CN" ? "zh-CN" : "en";
  const zh = lang === "zh-CN";
  const local = (entry: { label: string; labelZh?: string }) => zh ? entry.labelZh ?? entry.label : entry.label;
  const active = (findCommandSpec(activeCommand ?? "")?.name ?? activeCommand ?? "").toLowerCase();
  const [panels, setPanels] = useState<Panel[]>([]);
  const panelTopology = panels.map(panel => panel.group).join("|");
  const palette = useRef<HTMLElement | null>(null);
  const panelRefs = useRef<Record<string, HTMLElement | null>>({});
  const press = useRef<{ id: number; start: Point; timer: number; fired: boolean } | null>(null);
  const drag = useRef<Drag | null>(null);
  const invokers = useRef<Record<string, HTMLElement>>({});
  const requestedFocus = useRef<string | null>(null);
  const restoreFocus = useRef<HTMLElement | null>(null);

  const clearTimer = () => { if (press.current) window.clearTimeout(press.current.timer); };
  useEffect(() => clearTimer, []);
  useEffect(() => {
    if (!panels.length) return;
    const outside = (event: globalThis.PointerEvent) => {
      const target = event.target;
      if (!(target instanceof Node) || palette.current?.contains(target) ||
          Object.values(panelRefs.current).some(el => el?.contains(target))) return;
      setPanels(old => old.some(panel => !panel.detached) ? old.filter(panel => panel.detached) : old);
    };
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      const current = panels[panels.length - 1];
      if (current) close(current.group);
    };
    document.addEventListener("pointerdown", outside, true);
    document.addEventListener("keydown", escape);
    return () => {
      document.removeEventListener("pointerdown", outside, true);
      document.removeEventListener("keydown", escape);
    };
  }, [panels]);

  const place = (previous: Panel[]): Panel[] => {
    let changed = false;
    const next = previous.map(panel => {
      const position = clampPanel(panel, panelRefs.current[panel.group]?.getBoundingClientRect());
      if (distance(position, panel) < .25) return panel;
      changed = true;
      return { ...panel, ...position };
    });
    return changed ? next : previous;
  };
  // Only mounting or changing the panel set can require synchronous placement.
  // Position updates (including a drag) must not retrigger this layout effect.
  useLayoutEffect(() => { if (panelTopology) setPanels(place); }, [panelTopology]);
  useLayoutEffect(() => {
    if (requestedFocus.current) {
      const element = panelRefs.current[requestedFocus.current];
      (element?.querySelector<HTMLButtonElement>(".rhino-left-palette__action:not([aria-disabled='true'])") ??
        element?.querySelector<HTMLButtonElement>("button"))?.focus();
      requestedFocus.current = null;
    }
    if (restoreFocus.current) {
      if (restoreFocus.current.isConnected) restoreFocus.current.focus();
      else palette.current?.querySelector<HTMLButtonElement>("button")?.focus();
      restoreFocus.current = null;
    }
  }, [panels]);
  useEffect(() => {
    const resize = () => setPanels(place);
    window.addEventListener("resize", resize);
    const resizeObserver = new ResizeObserver(resize);
    Object.values(panelRefs.current).forEach(element => element && resizeObserver.observe(element));
    return () => { window.removeEventListener("resize", resize); resizeObserver.disconnect(); };
  }, [panelTopology]);

  const show = (group: string, anchor: HTMLElement, toggle = false, focus = false) => {
    if (!(toggle && panels.some(panel => panel.group === group && !panel.detached))) {
      invokers.current[group] = anchor;
      if (focus) requestedFocus.current = group;
    }
    const rect = anchor.getBoundingClientRect();
    const rail = palette.current;
    const right = rail?.contains(anchor) ? rail.getBoundingClientRect().right : rect.right;
    setPanels(previous => {
      const open = previous.find(panel => panel.group === group);
      if (open?.detached) return [...previous.filter(panel => panel !== open), open];
      const detached = previous.filter(panel => panel.detached);
      return open && toggle ? detached : [...detached, { group, detached: false, x: right + 4, y: rect.top }];
    });
  };
  const close = (group: string) => {
    if (panelRefs.current[group]?.contains(document.activeElement)) restoreFocus.current = invokers.current[group] ?? null;
    setPanels(old => old.filter(panel => panel.group !== group));
  };
  const change = (group: string, update: (panel: Panel) => Panel) =>
    setPanels(old => old.map(panel => panel.group === group ? update(panel) : panel));

  const run = (item: LeftToolbarItem, group: string, primary = false) =>
    dispatchLeftToolbarItem(item, command => {
      setPanels(old => old.filter(panel => panel.detached || panel.group !== group));
      if (primary && command === "Box" && onRunPrimaryBox) onRunPrimaryBox();
      else onRunCommand(command);
    }, message => onNotice?.(message), zh);

  const hint = (item: LeftToolbarItem, button: JSX.Element) => {
    const runnable = leftToolbarCommand(item);
    const name = runnable ?? item.macro ?? item.command;
    if (!name) return button;
    const variant = item.macro || (runnable && runnable.includes(" "));
    const description = variant ? toolIconHelp(item.macro ?? name)?.[zh ? 1 : 0] ?? local(item) : undefined;
    return <RhinoCommandHint command={name} label={item.labelZh ?? item.label} language={lang} description={description}
      tier={item.tier} planned={!runnable} macroOnly={!runnable && Boolean(item.macro)}>
      {button}
    </RhinoCommandHint>;
  };
  const begin = (event: PointerEvent<HTMLButtonElement>, group: string) => {
    if (event.button !== 0) return;
    clearTimer();
    const anchor = event.currentTarget;
    const state = { id: event.pointerId, start: eventPoint(event), timer: 0, fired: false };
    state.timer = window.setTimeout(() => {
      state.fired = true;
      show(group, anchor);
    }, 350);
    press.current = state;
  };
  const headerDown = (event: PointerEvent<HTMLElement>, panel: Panel) => {
    if (event.button !== 0 || (event.target as HTMLElement).closest("button")) return;
    drag.current = { id: event.pointerId, group: panel.group, origin: panel, pointer: eventPoint(event) };
    event.currentTarget.setPointerCapture(event.pointerId);
  };
  const headerMove = (event: PointerEvent<HTMLElement>) => {
    const moving = drag.current;
    const point = eventPoint(event);
    if (!moving || moving.id !== event.pointerId || distance(point, moving.pointer) < 4) return;
    const next = clampPanel({
      x: moving.origin.x + point.x - moving.pointer.x,
      y: moving.origin.y + point.y - moving.pointer.y,
    }, panelRefs.current[moving.group]?.getBoundingClientRect());
    change(moving.group, panel => ({ ...panel, ...next, detached: true }));
  };
  const headerUp = (event: PointerEvent<HTMLElement>) => {
    if (drag.current?.id === event.pointerId) drag.current = null;
  };
  const openNested = (item: LeftToolbarItem, anchor: HTMLElement, focus: boolean) => {
    if (item.nestedGroupId && groups.some(group => group.id === item.nestedGroupId)) show(item.nestedGroupId, anchor, false, focus);
    else onNotice?.(zh ? `${local(item)}：次级工具栏暂未启用。` : `${local(item)}: this nested toolbar is not yet available.`);
  };

  const portal = palette.current?.closest(".app") ?? (typeof document !== "undefined" ? document.body : null);
  return (
    <nav ref={palette} aria-label={t(lang, "sidebar.aria", "Rhino tool palette")} className="rhino-left-sidebar rhino-left-palette">
      <div className="rhino-left-sidebar__header"><MousePointer2 size={11} /><span>{t(lang, "sidebar.title", "Tools")}</span></div>
      <div className="rhino-left-sidebar__grid">
        <div className="rhino-left-sidebar__slot" style={{gridColumn:"1 / -1",justifySelf:"start"}}>
          <RhinoCommandHint command={SUPER_LINE} language={lang}><button type="button" aria-label={SUPER_LINE} aria-pressed={active==="superline"}
            title={zh?"SuperLine · 连续画线、闭合成面、分割面":"SuperLine · Draw connected edges, close and divide faces"}
            className={`rhino-sidebar-btn${active==="superline"?" is-active":""}`}
            onClick={event=>{setPanels(old=>old.filter(panel=>panel.detached));onRunCommand(SUPER_LINE);event.currentTarget.blur();}}>
            <Pencil size={16} strokeWidth={1.7} color="#ffc75c" aria-hidden="true" />
          </button></RhinoCommandHint>
        </div>
        {groups.map(group => {
          const primary = group.items.find(item => item.id === group.primary);
          const label = local(group);
          const expanded = panels.some(panel => panel.group === group.id);
          const enabled = Boolean(primary && leftToolbarCommand(primary));
          const isActive = Boolean(active && primary && leftToolbarCommand(primary)?.toLowerCase() === active);
          const flyout = zh ? `展开 ${label}` : `Open ${label} flyout`;
          const primaryButton = (
              <button type="button" className={`rhino-sidebar-btn${isActive ? " is-active" : ""}`}
                aria-label={label} aria-haspopup="dialog" aria-expanded={expanded} aria-pressed={isActive || undefined} aria-disabled={primary && !enabled ? true : undefined}
                title={primary?.command || primary?.macro ? undefined : flyout}
                onPointerDown={event => begin(event, group.id)}
                onPointerMove={event => { if (press.current?.id === event.pointerId && distance(press.current.start, eventPoint(event)) > 6) clearTimer(); }}
                onPointerUp={clearTimer} onPointerCancel={() => { clearTimer(); press.current = null; }} onPointerLeave={clearTimer}
                onClick={event => {
                  const fired = event.detail !== 0 && press.current?.fired;
                  press.current = null;
                  if (fired) return;
                  if (!primary) show(group.id, event.currentTarget, true, event.detail === 0);
                  else if (run(primary, group.id, true)) event.currentTarget.blur();
                }}>
                <RhinoLeftToolGlyph group={group.id} item={primary} />
              </button>
          );
          return (
            <div key={group.id} data-slot-id={group.id} className="rhino-left-sidebar__slot"
              onContextMenu={event => { event.preventDefault(); show(group.id, event.currentTarget); }}>
              {primary ? hint(primary, primaryButton) : <RhinoCommandTooltip command={label} language={lang} description={flyout}>{primaryButton}</RhinoCommandTooltip>}
              <RhinoCommandTooltip command={flyout} language={lang} description={zh ? `打开${label}工具组，选择其中的命令。` : `Open the ${label} tool group and choose a command.`}><button type="button" className="rhino-left-palette__corner" aria-label={flyout} aria-haspopup="dialog" aria-expanded={expanded}
                title={flyout} onClick={event => show(group.id, event.currentTarget, true, event.detail === 0)}
                onContextMenu={event => { event.preventDefault(); event.stopPropagation(); show(group.id, event.currentTarget); }}>
                <svg viewBox="0 0 6 6" width="6" height="6" aria-hidden="true" focusable="false"><polygon points="6,0 6,6 0,6" fill="currentColor" /></svg>
              </button></RhinoCommandTooltip>
            </div>
          );
        })}
      </div>
      {portal && createPortal(panels.map((panel, index) => {
        const group = groups.find(entry => entry.id === panel.group);
        if (!group) return null;
        const label = local(group);
        return (
          <div key={panel.group} className="rhino-left-palette__floating" style={{ left: panel.x, top: panel.y, zIndex: 82 + index }}
            ref={el => { panelRefs.current[group.id] = el; }}>
            <section className="rhino-left-palette__panel" role="dialog" aria-label={label}
              data-flyout-group={group.id} data-detached={panel.detached} data-columns={group.columns}>
              <header className="rhino-left-palette__title" onPointerDown={event => headerDown(event, panel)}
                onPointerMove={headerMove} onPointerUp={headerUp} onPointerCancel={headerUp} onLostPointerCapture={headerUp}>
                <GripHorizontal size={13} aria-hidden="true" /> <span>{label}</span>
                {!panel.detached && <RhinoCommandTooltip command={zh ? "分离工具栏" : "Detach toolbar"} language={lang} description={zh ? "将工具栏保留为独立浮动面板。" : "Keep this tool group open as an independent floating panel."}><button type="button" aria-label={zh ? "撕离工具栏" : "Detach toolbar"} onClick={() =>
                  change(group.id, current => ({ ...current, detached: true }))}><PanelTop size={12} /></button></RhinoCommandTooltip>}
                <RhinoCommandTooltip command={t(lang, "common.close", "Close")} language={lang} description={zh ? "关闭此浮动工具栏，不改变模型。" : "Close this floating toolbar without changing the model."}><button type="button" aria-label={t(lang, "common.close", "Close")} onClick={() => close(group.id)}><X size={13} /></button></RhinoCommandTooltip>
              </header>
              <div className="rhino-left-palette__grid" role="toolbar" aria-label={label}
                style={{ "--rhino-palette-columns": group.columns } as CSSProperties}>
                {group.id==="points-edit" && (["Point","Points"] as const).map((command,i)=>{
                  // Supplemental exact creation actions: do not replace any of the
                  // documented control-point commands or their verified glyphs.
                  const label=zh?(i?"多个点":"单点"):command,Icon=i?Waypoints:CircleDot;
                  const item:LeftToolbarItem={id:command,command,label,row:4,col:i+1,nested:false,tier:"P1",availability:true};
                  return <div key={command} data-exact-command={command} className="rhino-left-palette__tile" style={{gridRow:4,gridColumn:i+1}}>
                    {hint(item,<button type="button" className="rhino-left-palette__action" aria-label={label}
                      aria-pressed={active === command.toLowerCase() || undefined}
                      onClick={event=>{if(run(item,group.id))event.currentTarget.blur();}}><Icon size={24} aria-hidden="true"/></button>)}
                  </div>;
                })}
                {group.items.map(item => {
                  const cmd = leftToolbarCommand(item);
                  const isActive = Boolean(active && cmd?.toLowerCase() === active);
                  return (
                    <div key={item.id} className="rhino-left-palette__tile" data-item-id={item.id}
                      data-row={item.row} data-column={item.col} style={{ gridRow: item.row, gridColumn: item.col }}>
                      {hint(item, <button type="button" className="rhino-left-palette__action" aria-label={local(item)}
                        aria-disabled={!cmd || undefined} aria-pressed={isActive || undefined}
                        onClick={event => { if (run(item, group.id)) event.currentTarget.blur(); }}>
                        <RhinoLeftToolGlyph group={group.id} item={item} />
                      </button>)}
                      {item.nested && <RhinoCommandTooltip command={zh ? `展开 ${local(item)} 子集` : `Open ${local(item)} tools`} language={lang} planned={!item.nestedGroupId} description={zh ? `打开${local(item)}的相关命令组。` : `Open related commands for ${local(item)}.`}><button type="button" className="rhino-left-palette__corner"
                        aria-label={zh ? `展开 ${local(item)} 子集` : `Open ${local(item)} tools`} aria-disabled={!item.nestedGroupId || undefined} title={local(item)}
                        onClick={event => openNested(item, event.currentTarget, event.detail === 0)}>
                        <svg viewBox="0 0 6 6" width="6" height="6" aria-hidden="true" focusable="false"><polygon points="6,0 6,6 0,6" fill="currentColor" /></svg>
                      </button></RhinoCommandTooltip>}
                    </div>
                  );
                })}
              </div>
            </section>
          </div>
        );
      }), portal)}
    </nav>
  );
}
