import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent, type RefObject } from "react";
import { createPortal } from "react-dom";
import { DEFAULT_OSNAP_FILTERS, type ModelingAids, type OsnapFilters } from "../types/blueprint";
import { clampFloat, dockTarget, movedBeyondSlop, parseDock, type DockMode, type DockPlacement, type DockPoint, type DockRect } from "./rhinoOsnapDock";
import "./RhinoOsnapBar.css";

const useClientLayoutEffect = typeof window === "undefined" ? useEffect : useLayoutEffect;

const STORAGE = "tomo.rhino.osnap-dock.v1";
const LEFT_ID = "rhino-osnap-left-dock";
const SNAP_MODES = [
  ["end", "End", "端点", "端点"], ["near", "Near", "最近点", "近点"], ["point", "Point", "点", "点"],
  ["mid", "Mid", "中点", "中点"], ["cen", "Cen", "中心点", "中心"], ["int", "Int", "交点", "交点"],
  ["perp", "Perp", "垂点", "垂点"], ["tan", "Tan", "切点", "切点"], ["quad", "Quad", "四分点", "四分"],
  ["node", "Node", "节点", "节点"], ["vertex", "Vertex", "顶点", "顶点"],
] as const;

interface Props {
  aids: ModelingAids;
  filters?: OsnapFilters;
  onToggleFilter?: (key: keyof OsnapFilters) => void;
  onToggleProject?: () => void;
  onToggleMaster: () => void;
  statusRef: RefObject<HTMLDivElement>;
  zh: boolean;
  dockingEnabled?: boolean;
}

type Drag = { id: number; grip: HTMLButtonElement; start: DockPoint; offset: DockPoint; moved: boolean };
type Preview = { point: DockPoint; target: DockMode; rect: DockRect | null };

const readPlacement = () => {
  try { return parseDock(window.localStorage.getItem(STORAGE)); }
  catch { return parseDock(null); }
};

function dockRects(left: HTMLElement | null, status: HTMLDivElement | null) {
  // Idle marker has its own 10px height, immediately after the tools. Expand
  // hit-testing downward when there is free rail space, never up over tools.
  const leftBox = left?.getBoundingClientRect();
  const rail = left?.parentElement?.getBoundingClientRect();
  const bottom = status?.getBoundingClientRect() ?? null;
  return {
    bottom,
    left: leftBox && leftBox.width && leftBox.height && rail ? {
      left: leftBox.left, right: leftBox.right, top: Math.max(rail.top, leftBox.top),
      bottom: Math.min(rail.bottom, bottom?.top ?? Infinity, Math.max(leftBox.bottom, leftBox.top + 48)),
    } : null,
  };
}

export function RhinoOsnapBar({ aids, filters, onToggleFilter, onToggleProject, onToggleMaster, statusRef, zh, dockingEnabled = true }: Props) {
  const [placement, setPlacement] = useState<DockPlacement>(readPlacement);
  const [left, setLeft] = useState<HTMLElement | null>(null);
  const [preview, setPreview] = useState<Preview | null>(null);
  const [floatPoint, setFloatPoint] = useState<DockPoint>({ x: 8, y: 8 });
  const drag = useRef<Drag | null>(null);
  const bar = useRef<HTMLDivElement>(null);
  const grip = useRef<HTMLButtonElement>(null);
  const focusAfterMove = useRef(false);
  const activeMode = !dockingEnabled || (placement.mode === "left" && !left) ? "bottom" : placement.mode;

  useClientLayoutEffect(() => {
    // The workspace may remove the rail when switching layouts. When it is
    // absent, keep the single control group accessible in the status bar.
    const anchor = document.getElementById(LEFT_ID);
    const visible = anchor && anchor.getClientRects().length ? anchor : null;
    if (visible !== left) setLeft(visible);
  });
  useEffect(() => {
    const resize = () => {
      const next = document.getElementById(LEFT_ID);
      setLeft(next && next.getClientRects().length ? next : null);
    };
    window.addEventListener("resize", resize);
    return () => window.removeEventListener("resize", resize);
  }, []);

  useEffect(() => {
    try { window.localStorage.setItem(STORAGE, JSON.stringify(placement)); }
    catch { /* Restricted storage must not disable the toolbar. */ }
  }, [placement]);

  useClientLayoutEffect(() => {
    if (focusAfterMove.current) {
      grip.current?.focus({ preventScroll: true });
      focusAfterMove.current = false;
    }
    if (placement.mode !== "floating" || activeMode !== "floating") return;
    const refit = () => {
      const size = bar.current?.getBoundingClientRect();
      if (size) {
        const point = clampFloat(placement, size, { width: window.innerWidth, height: window.innerHeight });
        setFloatPoint(prev => prev.x === point.x && prev.y === point.y ? prev : point);
      }
    };
    refit();
    window.addEventListener("resize", refit);
    const watcher = typeof ResizeObserver !== "undefined" ? new ResizeObserver(refit) : null;
    if (bar.current) watcher?.observe(bar.current);
    return () => { window.removeEventListener("resize", refit); watcher?.disconnect(); };
  }, [placement, activeMode]);

  const stop = () => {
    const current = drag.current;
    drag.current = null;
    if (current?.grip.hasPointerCapture(current.id)) current.grip.releasePointerCapture(current.id);
    setPreview(null);
  };

  useEffect(() => {
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || !drag.current) return;
      event.preventDefault();
      event.stopImmediatePropagation();
      stop();
    };
    window.addEventListener("keydown", escape, true);
    return () => window.removeEventListener("keydown", escape, true);
  }, []);

  const locate = (event: PointerEvent, current: Drag): Preview => {
    const point = { x: event.clientX, y: event.clientY };
    const rects = dockRects(left, statusRef.current);
    const target = dockTarget(point, rects.left, rects.bottom);
    return {
      target,
      point: { x: point.x - current.offset.x, y: point.y - current.offset.y },
      rect: target === "floating" ? null : rects[target],
    };
  };
  const move = (next: DockPlacement) => {
    focusAfterMove.current = true;
    setPlacement(next);
  };

  const descriptions = zh ? "拖曳物件锁点栏（按 Enter 切换停靠位置）" : "Drag Osnap toolbar (Enter cycles dock positions)";
  const folded = activeMode === "floating" && placement.mode === "floating" && placement.folded;
  const choices = [
    ...SNAP_MODES.map(([key, en, local, compact]) => ({
      key, en, local, compact,
      checked: filters?.[key] ?? DEFAULT_OSNAP_FILTERS[key],
      change: onToggleFilter ? () => onToggleFilter(key) : undefined,
    })),
    { key: "project", en: "Project", local: "投影", compact: "投影", checked: !!aids.osnapProject, change: onToggleProject },
    { key: "disable", en: "Disable", local: "停用", compact: "停用", checked: !aids.osnap, change: onToggleMaster },
  ];
  const content = (
    <div ref={bar} className={`rhino-osnap-bar rhino-osnap-bar--${activeMode}${activeMode === "bottom" ? " rhino-status-bar__row rhino-status-bar__row--2 rhino-status-bar__osnap-row" : ""}`}
      data-osnap-dock={activeMode} style={activeMode === "floating" ? { left: floatPoint.x, top: floatPoint.y } : undefined}>
      {dockingEnabled && <button ref={grip} type="button" className="rhino-osnap-bar__grip" aria-label={descriptions} title={descriptions}
        onPointerDown={event => {
          if (event.button !== 0 || !event.isPrimary || drag.current) return;
          const box = bar.current?.getBoundingClientRect();
          const start = { x: event.clientX, y: event.clientY };
          event.currentTarget.setPointerCapture(event.pointerId);
          drag.current = { id: event.pointerId, grip: event.currentTarget, start, moved: false,
            offset: { x: Math.max(0, Math.min(event.clientX - (box?.left ?? event.clientX), 18)), y: 10 } };
        }}
        onPointerMove={event => {
          const current = drag.current;
          if (current?.id !== event.pointerId) return;
          current.moved ||= movedBeyondSlop(current.start, { x: event.clientX, y: event.clientY });
          if (current.moved) setPreview(locate(event, current));
        }}
        onPointerUp={event => {
          const current = drag.current;
          if (current?.id !== event.pointerId) return;
          const next = current.moved ? locate(event, current) : null;
          stop();
          if (!next) return;
          move(next.target === "floating" ?
            { mode: "floating", ...next.point, folded } : { mode: next.target });
        }}
        onPointerCancel={event => { if (drag.current?.id === event.pointerId) stop(); }}
        onLostPointerCapture={event => { if (drag.current?.id === event.pointerId) stop(); }}
        onClick={event => {
          if (event.detail !== 0) return;
          if (activeMode === "bottom" && left) move({ mode: "left" });
          else if (activeMode !== "floating") move({ mode: "floating", x: window.innerWidth / 3, y: window.innerHeight / 3, folded: false });
          else move({ mode: "bottom" });
        }}>
        {activeMode === "left" ? `⋮⋮ ${zh ? "锁点" : "OSnap"}` : "⋮⋮"}
      </button>}
      {activeMode === "floating" && (
        <button type="button" className="rhino-osnap-bar__fold" aria-expanded={!folded}
          aria-label={folded ? (zh ? "展开物件锁点" : "Expand Osnap") : (zh ? "折叠物件锁点" : "Collapse Osnap")}
          onClick={() => setPlacement(prev => prev.mode === "floating" ? { ...prev, folded: !prev.folded } : prev)}>
          {folded ? "+" : "−"}
        </button>
      )}
      <div className="rhino-osnap-bar__choices" role="group" aria-label={zh ? "物件锁点" : "Osnap filters"} hidden={folded}>
        {choices.map(choice => (
          <label key={choice.key} className="rhino-osnap-bar__check" title={zh ? choice.local : choice.en}>
            <input type="checkbox" aria-label={zh ? choice.local : choice.en}
              data-osnap-mode={choice.key} checked={choice.checked} onChange={choice.change} disabled={!choice.change} />
            <span>{zh ? choice.local : choice.en}</span>
          </label>
        ))}
      </div>
    </div>
  );

  const marker = preview && (preview.rect ?
    { left: preview.rect.left, top: preview.rect.top, width: preview.rect.right - preview.rect.left, height: preview.rect.bottom - preview.rect.top } :
    { left: Math.max(8, Math.min(window.innerWidth - 168, preview.point.x)),
      top: Math.max(8, Math.min(window.innerHeight - 36, preview.point.y)), width: 160, height: 28 });
  return <>
    {activeMode === "left" && left ? createPortal(content, left) :
      activeMode === "floating" ? createPortal(content, document.body) : content}
    {marker && createPortal(
      <div className="rhino-osnap-bar__preview" aria-hidden="true" data-osnap-target={preview?.target} style={marker}>
        {preview?.target === "floating" ? "OSnap" : null}
      </div>, document.body)}
  </>;
}
