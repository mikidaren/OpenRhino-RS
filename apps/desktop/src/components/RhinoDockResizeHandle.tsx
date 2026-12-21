import { useEffect, useRef, useState, type PointerEvent, type ReactNode } from "react";
import { createDockResize, dockLimits, nextDockWidth, type DockController, type DockSide } from "../viewport/rhinoDockWidths";
import "./RhinoDockResizeHandle.css";

export function RhinoLeftDockFrame({ children }: { children: ReactNode }) {
  return <div className="rhino-left-dock-frame">{children}</div>;
}

export function RhinoDockResizeHandle({ side, controller, language, controls }: {
  side: DockSide;
  controller: DockController;
  language?: string;
  controls?: string;
}) {
  const gesture = useRef<{ id: number; target: HTMLDivElement; resize: ReturnType<typeof createDockResize> }>();
  const current = useRef(controller);
  current.current = controller;
  const [dragging, setDragging] = useState(false);
  const label = language === "zh-CN"
    ? (side === "left" ? "调整左侧工具栏宽度" : "调整右侧面板宽度")
    : (side === "left" ? "Resize left tool palette" : "Resize right dock");
  const finish = (clientX?: number) => {
    const active = gesture.current;
    if (!active) return;
    gesture.current = undefined;
    if (active.target.hasPointerCapture(active.id)) active.target.releasePointerCapture(active.id);
    if (clientX !== undefined) current.current.commit(active.resize.toWidth(clientX));
    current.current.preview(undefined);
    setDragging(false);
  };
  useEffect(() => {
    const cancel = () => finish();
    const escape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || !gesture.current) return;
      event.preventDefault();
      event.stopPropagation();
      finish();
    };
    window.addEventListener("blur", cancel);
    window.addEventListener("keydown", escape, true);
    return () => {
      window.removeEventListener("blur", cancel);
      window.removeEventListener("keydown", escape, true);
      const active = gesture.current;
      gesture.current = undefined;
      if (active) current.current.preview(undefined);
    };
  }, []);
  const ours = (e: PointerEvent<HTMLDivElement>) => gesture.current?.id === e.pointerId;
  const {min, max} = dockLimits[side];
  return <div
    className={`rhino-dock-resize rhino-dock-resize--${side}${dragging ? " is-dragging" : ""}`}
    data-dock-resize={side}
    role="separator" tabIndex={0} aria-orientation="vertical" aria-label={label} aria-controls={controls}
    aria-valuemin={min} aria-valuemax={max} aria-valuenow={controller.width}
    onPointerDown={e => {
      if (e.button !== 0 || !e.isPrimary || gesture.current) return;
      e.stopPropagation();
      e.preventDefault();
      e.currentTarget.focus({ preventScroll: true });
      e.currentTarget.setPointerCapture(e.pointerId);
      gesture.current = {
        id: e.pointerId,
        target: e.currentTarget,
        resize: createDockResize(side, controller.width, e.clientX, controller.scale),
      };
      setDragging(true);
    }}
    onPointerMove={e => {
      if (!ours(e)) return;
      e.stopPropagation();
      current.current.preview(gesture.current!.resize.toWidth(e.clientX));
    }}
    onPointerUp={e => { if (ours(e)) { e.stopPropagation(); finish(e.clientX); } }}
    onPointerCancel={e => { if (ours(e)) finish(); }}
    onLostPointerCapture={e => { if (ours(e)) finish(); }}
    onKeyDown={e => {
      const width = nextDockWidth(side, controller.width, e.key);
      if (width === undefined || e.ctrlKey || e.altKey || e.metaKey || e.shiftKey) return;
      e.preventDefault();
      e.stopPropagation();
      if (!gesture.current) controller.commit(width);
    }}
  />;
}
