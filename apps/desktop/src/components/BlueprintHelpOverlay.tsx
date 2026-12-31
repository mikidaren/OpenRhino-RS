import { useEffect, useId, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { createPortal } from "react-dom";
import type { NodeSpec } from "../types/blueprint";
import type { BlueprintLanguage } from "../core/blueprint/blueprintReadability";
import { blueprintNodeHelp, blueprintPinHelp } from "../core/blueprint/blueprintComponentHelp";
import { createTooltipTiming, placeTooltip, type TooltipStage } from "./rhinoTooltipTiming";
import "./RhinoCommandTooltip.css";

export function blueprintHelpTrigger(kind: string) {
  return { "data-bp-help-kind": kind };
}

/** One delegated popup for the ribbon, searchable menu, canvas and ports.
 * Moving through a large graph never allocates a timer/popup for each node. */
export function BlueprintHelpOverlay({ root, catalog, language }: {
  root: RefObject<HTMLDivElement>;
  catalog: ReadonlyMap<string, NodeSpec>;
  language: BlueprintLanguage;
}) {
  const id = useId();
  const card = useRef<HTMLDivElement>(null);
  const anchor = useRef<HTMLElement>();
  const timing = useRef<ReturnType<typeof createTooltipTiming>>();
  const [stage, setStage] = useState<TooltipStage>("hidden");
  const [trigger, setTrigger] = useState<HTMLElement>();
  const zh = language === "zh-CN";

  useEffect(() => {
    const container = root.current;
    if (!container) return;
    const doc = container.ownerDocument;
    const win = doc.defaultView;
    const popupTiming = createTooltipTiming(setStage);
    timing.current = popupTiming;
    const find = (target: EventTarget | null) =>
      target instanceof Element ? target.closest<HTMLElement>("[data-bp-help-kind]") ?? undefined : undefined;
    const stop = () => {
      popupTiming.dismiss();
      anchor.current = undefined;
      setTrigger(undefined);
    };
    const start = (el: HTMLElement, source: "trigger" | "focus") => {
      if (el !== anchor.current) {
        popupTiming.dismiss();
        anchor.current = el;
        setTrigger(el);
      }
      popupTiming.enter(source);
    };
    const enter = (e: PointerEvent) => {
      const el = find(e.target);
      if (el && el !== find(e.relatedTarget) && e.pointerType !== "touch" && e.buttons === 0) start(el, "trigger");
    };
    const leave = (e: PointerEvent) => {
      const el = find(e.target);
      if (el && el === anchor.current && el !== find(e.relatedTarget)) popupTiming.leave("trigger");
    };
    const motion = (e: PointerEvent) => {
      if (e.movementX || e.movementY) popupTiming.motion();
    };
    const focus = (e: FocusEvent) => {
      const el = find(e.target);
      if (el?.matches(":focus-visible")) start(el, "focus");
    };
    const blur = (e: FocusEvent) => {
      const el = find(e.target);
      if (el && el === anchor.current) popupTiming.leave("focus");
    };
    const escape = (e: KeyboardEvent) => { if (e.key === "Escape") stop(); };
    container.addEventListener("pointerover", enter);
    container.addEventListener("pointerout", leave);
    container.addEventListener("pointermove", motion);
    container.addEventListener("pointerdown", stop, true);
    container.addEventListener("focusin", focus);
    container.addEventListener("focusout", blur);
    doc.addEventListener("keydown", escape, true);
    win?.addEventListener("blur", stop);
    return () => {
      popupTiming.destroy();
      container.removeEventListener("pointerover", enter);
      container.removeEventListener("pointerout", leave);
      container.removeEventListener("pointermove", motion);
      container.removeEventListener("pointerdown", stop, true);
      container.removeEventListener("focusin", focus);
      container.removeEventListener("focusout", blur);
      doc.removeEventListener("keydown", escape, true);
      win?.removeEventListener("blur", stop);
    };
  }, [root]);

  const visible = !!trigger && stage !== "hidden";
  const spec = visible ? catalog.get(trigger.dataset.bpHelpKind ?? "") : undefined;
  const pins = trigger?.dataset.bpHelpDirection === "Input" ? spec?.inputs : spec?.outputs;
  const pin = pins?.find(item => item.id === trigger?.dataset.bpHelpPin);
  const help = spec && (pin
    ? blueprintPinHelp(pin, language, trigger?.dataset.bpHelpConnected === "true", spec.kind)
    : blueprintNodeHelp(spec, language));
  const host = trigger?.closest<HTMLElement>("dialog[open]") ?? trigger?.ownerDocument.body;
  const hasHelp = !!help;

  useLayoutEffect(() => {
    const panel = card.current;
    const win = trigger?.ownerDocument.defaultView;
    if (!panel || !trigger || !host || !win || !hasHelp || !visible) return;
    const previous = trigger.getAttribute("aria-describedby");
    trigger.setAttribute("aria-describedby", [previous, id].filter(Boolean).join(" "));
    if (typeof panel.showPopover === "function" && !panel.matches(":popover-open")) {
      try { panel.showPopover(); } catch { /* The canvas may have just closed. */ }
    }
    const reposition = () => {
      if (!trigger.isConnected || !root.current?.contains(trigger) || trigger.getClientRects().length === 0) {
        timing.current?.dismiss();
        return;
      }
      const pos = placeTooltip(trigger.getBoundingClientRect(), panel.getBoundingClientRect(), win.innerWidth, win.innerHeight);
      panel.style.left = `${pos.left}px`;
      panel.style.top = `${pos.top}px`;
      panel.style.visibility = "visible";
    };
    reposition();
    win.addEventListener("resize", reposition);
    // Wheel/pan changes can cull the anchor without dispatching pointerleave.
    win.addEventListener("scroll", reposition, true);
    const observer = typeof MutationObserver === "undefined" ? null : new MutationObserver(reposition);
    if (root.current) observer?.observe(root.current, { childList: true, subtree: true });
    return () => {
      win.removeEventListener("resize", reposition);
      win.removeEventListener("scroll", reposition, true);
      observer?.disconnect();
      if (previous === null) trigger.removeAttribute("aria-describedby");
      else trigger.setAttribute("aria-describedby", previous);
    };
  }, [root, host, trigger, id, stage, hasHelp, visible, language]);

  return help && host ? createPortal(
    <div id={id} ref={card} role="tooltip" {...{ popover: "manual" }}
      className="rhino-command-tooltip bp-component-help" data-stage={stage}
      onPointerEnter={e => { if (e.pointerType !== "touch") timing.current?.enter("card"); }}
      onPointerLeave={e => { if (e.pointerType !== "touch") timing.current?.leave("card"); }}>
      <strong className="rhino-command-tooltip__title">{help.title}</strong>
      {stage === "detail" && <dl className="rhino-command-tooltip__copy">
        {help.rows.filter(row => row.value).map(row => (
          <div key={row.label}><dt>{row.label}</dt><dd>{row.value}</dd></div>
        ))}
        <div><dt>{zh ? "用法" : "How to use"}</dt>
          <dd><ol>{help.steps.map(step => <li key={step}>{step}</li>)}</ol></dd>
        </div>
      </dl>}
    </div>, host,
  ) : null;
}
