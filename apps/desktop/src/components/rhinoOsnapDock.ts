export type DockPoint = { x: number; y: number };
type Size = { width: number; height: number };
export type DockRect = { left: number; right: number; top: number; bottom: number };
export type DockMode = "bottom" | "left" | "floating";
export type DockPlacement = { mode: "bottom" | "left" } |
  ({ mode: "floating"; folded: boolean } & DockPoint);

const contains = (point: DockPoint, rect: DockRect | null) => rect &&
  rect.right > rect.left && rect.bottom > rect.top &&
  point.x >= rect.left && point.x <= rect.right && point.y >= rect.top && point.y <= rect.bottom;

export function dockTarget(point: DockPoint, left: DockRect | null, bottom: DockRect | null): DockMode {
  if (contains(point, bottom)) return "bottom";
  if (contains(point, left)) return "left";
  return "floating";
}

export function movedBeyondSlop(from: DockPoint, to: DockPoint) {
  return Math.hypot(from.x - to.x, from.y - to.y) >= 5;
}

export function clampFloat(point: DockPoint, size: Size, viewport: Size): DockPoint {
  const margin = 8;
  const fit = (p: number, s: number, v: number) => Math.max(margin, Math.min(v - s - margin, p));
  return { x: fit(point.x, size.width, viewport.width), y: fit(point.y, size.height, viewport.height) };
}

export function parseDock(raw: string | null): DockPlacement {
  try {
    const entry = JSON.parse(raw ?? "null");
    if (entry?.mode === "left") return { mode: "left" };
    if (entry?.mode === "floating" && Number.isFinite(entry.x) && Number.isFinite(entry.y)) {
      return { mode: "floating", x: entry.x, y: entry.y, folded: entry.folded === true };
    }
  } catch { /* Ignore malformed or prior-version preferences. */ }
  return { mode: "bottom" };
}
