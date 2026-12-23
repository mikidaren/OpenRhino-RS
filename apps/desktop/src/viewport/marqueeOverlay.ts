import type { MarqueeState } from "./marqueeSelect";

/** Only the DOM rectangle. CAD selection continues to use the original
 * down/release coordinates, not measured DOM bounds or pointer samples. */
export function paintMarqueeOverlay(node: HTMLDivElement | null, marquee: MarqueeState | null) {
  if (!node) return;
  if (!marquee) { node.hidden = true; return; }
  const { startX, startY, curX, curY } = marquee;
  const windowSelect = marquee.windowSelect ?? curX >= startX;
  node.style.left = `${Math.min(startX, curX)}px`;
  node.style.top = `${Math.min(startY, curY)}px`;
  node.style.width = `${Math.abs(curX - startX)}px`;
  node.style.height = `${Math.abs(curY - startY)}px`;
  node.style.border = windowSelect
    ? "1.5px solid rgba(56, 152, 255, 0.95)"
    : "1.5px dashed rgba(64, 214, 128, 0.95)";
  node.style.background = windowSelect ? "rgba(56, 152, 255, 0.12)" : "rgba(64, 214, 128, 0.12)";
  node.dataset.selection = windowSelect ? "window" : "crossing";
  node.hidden = false;
}
