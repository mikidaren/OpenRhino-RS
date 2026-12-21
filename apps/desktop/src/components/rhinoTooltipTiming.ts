export type TooltipStage = "hidden" | "label" | "detail";
type Source = "trigger" | "focus" | "card";

export function createTooltipTiming(publish: (stage: TooltipStage) => void) {
  let stage: TooltipStage = "hidden";
  let dwell: ReturnType<typeof setTimeout> | undefined;
  let exit: ReturnType<typeof setTimeout> | undefined;
  const inside = new Set<Source>();
  const change = (next: TooltipStage) => {
    if (next === stage) return;
    stage = next;
    publish(stage);
  };
  const clear = () => { clearTimeout(dwell); clearTimeout(exit); };
  const dismiss = () => { clear(); inside.clear(); change("hidden"); };
  const dwellHere = () => {
    clearTimeout(dwell);
    if (stage === "label" && (inside.has("trigger") || inside.has("focus"))) {
      dwell = setTimeout(() => change("detail"), 1000);
    }
  };
  return {
    enter(source: Source) {
      if (inside.has(source)) return;
      inside.add(source);
      clearTimeout(exit);
      if (stage === "hidden") change("label");
      if (source !== "card") dwellHere();
    },
    leave(source: Source) {
      inside.delete(source);
      if (!inside.has("trigger") && !inside.has("focus")) clearTimeout(dwell);
      if (stage !== "hidden" && inside.size === 0) {
        clearTimeout(exit);
        exit = setTimeout(dismiss, 150);
      }
    },
    motion() { if (inside.has("trigger")) dwellHere(); },
    dismiss,
    destroy() { clear(); inside.clear(); },
  };
}

export function tooltipTitle(command: string, label?: string, zh = false, planned = false) {
  const title = zh && label && label !== command ? `${label} | ${command}` : command;
  return title + (planned ? (zh ? "（规划中）" : " (Planned)") : "");
}

export function placeTooltip(
  anchor: Pick<DOMRect,"left"|"top"|"bottom">,
  card: Pick<DOMRect,"width"|"height">,
  vw: number, vh: number,
) {
  const pad = 8;
  const gap = 6;
  const clamp = (n: number, max: number) => Math.max(pad, Math.min(n, max));
  const below = anchor.bottom + gap;
  const above = anchor.top - card.height - gap;
  return {
    left: clamp(anchor.left, vw - card.width - pad),
    top: clamp(below + card.height <= vh - pad || above < pad ? below : above, vh - card.height - pad),
  };
}
