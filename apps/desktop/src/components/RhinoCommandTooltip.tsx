import { cloneElement, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import type { HTMLAttributes, ReactElement, PointerEvent as ReactPointerEvent } from "react";
import { createPortal } from "react-dom";
import type { AppLanguage } from "../i18n";
import type { CommandTooltipText, CommandTooltipTier } from "../rhino/commandTooltipCatalogTypes";
import { createTooltipTiming, placeTooltip, tooltipTitle, type TooltipStage } from "./rhinoTooltipTiming";
import "./RhinoCommandTooltip.css";

export interface RhinoCommandTooltipProps {
  children: ReactElement<HTMLAttributes<HTMLElement>>;
  command: string;
  label?: string;
  language?: AppLanguage;
  tier?: CommandTooltipTier;
  planned?: boolean;
  aliases?: readonly string[];
  shortcut?: string;
  category?: string;
  copy?: CommandTooltipText;
  description?: string;
}

type BrowserElement = HTMLElement & { currentCSSZoom?: number };
type TooltipLease = { close: () => void };
const activeByDocument = new WeakMap<Document, TooltipLease>();

export function RhinoCommandTooltip({
  children, command, label, language, tier, planned = false, aliases, shortcut, category, copy, description,
}: RhinoCommandTooltipProps) {
  const id = useId();
  const zh = language === "zh-CN";
  const anchor = useRef<HTMLElement | null>(null);
  const card = useRef<HTMLDivElement>(null);
  const lastXY = useRef<[number, number]>();
  const [stage, setStage] = useState<TooltipStage>("hidden");
  const timing = useRef<ReturnType<typeof createTooltipTiming>>();
  timing.current ??= createTooltipTiming(setStage);

  const lease = useRef<TooltipLease>();
  lease.current ??= {
    close: () => {
      if (anchor.current && activeByDocument.get(anchor.current.ownerDocument) === lease.current) {
        activeByDocument.delete(anchor.current.ownerDocument);
      }
      timing.current!.dismiss();
      anchor.current = null;
      lastXY.current = undefined;
    },
  };
  const start = (source: "trigger" | "focus", el: HTMLElement) => {
    const prior = activeByDocument.get(el.ownerDocument);
    if (prior && prior !== lease.current) prior.close();
    activeByDocument.set(el.ownerDocument, lease.current!);
    anchor.current = el;
    timing.current!.enter(source);
  };

  useEffect(() => () => {
    const doc = anchor.current?.ownerDocument;
    if (doc && activeByDocument.get(doc) === lease.current) activeByDocument.delete(doc);
    timing.current!.destroy();
  }, []);
  useEffect(() => { lease.current!.close(); }, [command]);

  const visible = stage !== "hidden";
  const el = visible ? anchor.current : null;
  const host = el?.closest<HTMLElement>("dialog[open]") ?? el?.ownerDocument.body;
  useLayoutEffect(() => {
    const panel = card.current;
    const win = el?.ownerDocument.defaultView;
    if (!panel || !el || !host || !win) return;
    if (typeof panel.showPopover === "function" && !panel.matches(":popover-open")) {
      try { panel.showPopover(); } catch { /* Native dialog may have just closed. */ }
    }
    // Body portals are usually unscaled. Native dialogs may live under a
    // zoomed ribbon; express all offsets and dimensions in viewport CSS px.
    panel.style.zoom = String(1 / ((host as BrowserElement).currentCSSZoom || 1));
    const reflow = () => {
      const rect = el.getBoundingClientRect();
      if (!el.isConnected || !rect.width || !rect.height || (host.tagName === "DIALOG" && !(host as HTMLDialogElement).open)) {
        lease.current!.close(); return;
      }
      const bounds = panel.getBoundingClientRect();
      const next = placeTooltip(rect, bounds, win.innerWidth, win.innerHeight);
      panel.style.left = `${next.left}px`;
      panel.style.top = `${next.top}px`;
      panel.style.visibility = "visible";
    };
    reflow();
    win.addEventListener("resize", reflow);
    win.addEventListener("scroll", reflow, true);
    const observer = typeof ResizeObserver === "undefined" ? null : new ResizeObserver(reflow);
    observer?.observe(panel);
    observer?.observe(el);
    return () => {
      win.removeEventListener("resize", reflow);
      win.removeEventListener("scroll", reflow, true);
      observer?.disconnect();
    };
  }, [el, host, stage, command, language, label, copy, description, aliases, shortcut, category, planned, tier]);

  useEffect(() => {
    if (!el || !host) return;
    const doc = el.ownerDocument;
    const win = doc.defaultView;
    const close = () => lease.current!.close();
    const onEscape = (event: KeyboardEvent) => {
      if (event.key !== "Escape" || activeByDocument.get(doc) !== lease.current) return;
      // Dismiss only our own card; the enclosing dialog/menu still owns Escape.
      close();
    };
    const hidden = () => { if (doc.visibilityState === "hidden") close(); };
    doc.addEventListener("keydown", onEscape, true);
    doc.addEventListener("visibilitychange", hidden);
    win?.addEventListener("blur", close);
    if (host.tagName === "DIALOG") host.addEventListener("close", close);
    return () => {
      doc.removeEventListener("keydown", onEscape, true);
      doc.removeEventListener("visibilitychange", hidden);
      win?.removeEventListener("blur", close);
      if (host.tagName === "DIALOG") host.removeEventListener("close", close);
    };
  }, [el, host]);

  const props = children.props;
  const describedBy = [props["aria-describedby"], visible && id].filter(Boolean).join(" ");
  const position = (event: ReactPointerEvent<HTMLElement>): [number, number] => [event.clientX, event.clientY];
  const trigger = cloneElement(children, {
    title: undefined,
    "aria-describedby": describedBy || undefined,
    onPointerEnter(e) {
      props.onPointerEnter?.(e);
      if (!e.defaultPrevented && e.pointerType !== "touch" && e.buttons === 0) {
        lastXY.current = position(e);
        start("trigger", e.currentTarget);
      }
    },
    onPointerMove(e) {
      props.onPointerMove?.(e);
      const xy = position(e);
      if (lastXY.current?.[0] !== xy[0] || lastXY.current?.[1] !== xy[1]) {
        lastXY.current = xy;
        timing.current!.motion();
      }
    },
    onPointerLeave(e) {
      props.onPointerLeave?.(e);
      timing.current!.leave("trigger");
    },
    onPointerDown(e) { lease.current!.close(); props.onPointerDown?.(e); },
    onFocus(e) {
      props.onFocus?.(e);
      if (!e.defaultPrevented && e.currentTarget.matches(":focus-visible")) start("focus", e.currentTarget);
    },
    onBlur(e) { props.onBlur?.(e); timing.current!.leave("focus"); },
    onClick(e) { lease.current!.close(); props.onClick?.(e); },
  });

  const title = tooltipTitle(command, label, zh, planned);
  const popup = visible && host ? createPortal(
    <div id={id} ref={card} role="tooltip" {...{popover:"manual"}} data-stage={stage}
      className="rhino-command-tooltip"
      onPointerEnter={e => { if (e.pointerType !== "touch") timing.current!.enter("card"); }}
      onPointerLeave={e => { if (e.pointerType !== "touch") timing.current!.leave("card"); }}>
      <strong className="rhino-command-tooltip__title">{title}</strong>
      {stage === "detail" && <>
        {!copy && description && <dl className="rhino-command-tooltip__copy"><div><dt>{zh ? "定义" : "Definition"}</dt><dd>{description}</dd></div></dl>}
        {copy && <dl className="rhino-command-tooltip__copy">
          <div><dt>{zh ? "定义" : "Definition"}</dt><dd>{copy.definition}</dd></div>
          <div><dt>{zh ? "适用" : "Use for"}</dt><dd>{copy.uses}</dd></div>
          <div><dt>{zh ? "步骤" : "Steps"}</dt><dd><ol>
            {copy.steps.map((step, i) => <li key={i}>{step}</li>)}
          </ol></dd></div>
        </dl>}
        <dl className="rhino-command-tooltip__meta">
          {!!aliases?.length && <div><dt>{zh ? "别名" : "Aliases"}</dt><dd>{aliases.join(", ")}</dd></div>}
          {shortcut && <div><dt>{zh ? "快捷键" : "Shortcut"}</dt><dd>{shortcut}</dd></div>}
          {category && <div><dt>{zh ? "分类" : "Category"}</dt><dd>{category}</dd></div>}
          <div><dt>{zh ? "状态" : "Status"}</dt><dd>
            {planned ? (zh ? "● 规划中" : "● Planned") : (zh ? "可用" : "Available")}{tier && ` · ${tier}`}
          </dd></div>
        </dl>
      </>}
    </div>, host
  ) : null;
  return <>{trigger}{popup}</>;
}
