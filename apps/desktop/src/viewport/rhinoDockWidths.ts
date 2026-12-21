import { DEFAULT_RHINO_UI_SCALE } from "./graphicsQuality";

export const DOCK_WIDTHS_KEY = "tomo3d.rhinoDockWidths.v1";
export type DockSide = "left" | "right";
const leftWidths = [76, 112, 148] as const;
export const dockLimits = {
  left: { min: leftWidths[0], max: leftWidths[2] },
  right: { min: 220, max: 520 },
};
const defaults = { left: 76, right: 280 };
export type DockWidths = typeof defaults;
export type DockController = {
  width: number;
  scale: number;
  preview(width: number | undefined): void;
  commit(width: number): void;
};

function fittedWidth(side: DockSide, width: number): number {
  const { min, max } = dockLimits[side];
  const clamped = Math.max(min, Math.min(max, width));
  return side === "left" ? leftWidths[Math.round((clamped - min) / 36)]! : Math.round(clamped);
}

export function loadDockWidths(storage?: Pick<Storage, "getItem">): DockWidths {
  try {
    const raw = (storage ?? window.localStorage).getItem(DOCK_WIDTHS_KEY);
    const v: Partial<DockWidths> | null = raw ? JSON.parse(raw) : null;
    return {
      left: leftWidths.some(width => width === v?.left) ? v!.left! : defaults.left,
      right: typeof v?.right === "number" && Number.isFinite(v.right) ? fittedWidth("right", v.right) : defaults.right,
    };
  } catch {
    return { ...defaults };
  }
}

export function saveDockWidths(widths: DockWidths, storage?: Pick<Storage, "setItem">): void {
  try { (storage ?? window.localStorage).setItem(DOCK_WIDTHS_KEY, JSON.stringify(widths)); }
  catch { /* Privacy/storage limits must not disable resizing in the current session. */ }
}

export function createDockResize(side: DockSide, startWidth: number, startX: number, scale: number) {
  // clientX is in viewport CSS pixels regardless of devicePixelRatio or the
  // element's zoom. Width preferences are measured at the 135% reference.
  const toNominal = (side === "left" ? 1 : -1) * DEFAULT_RHINO_UI_SCALE / scale;
  let moved = false;
  return {
    toWidth(clientX: number) {
      const delta = clientX - startX;
      if (Math.abs(delta) >= 4) moved = true;
      return moved ? fittedWidth(side, startWidth + delta * toNominal) : startWidth;
    },
  };
}

export function nextDockWidth(side: DockSide, width: number, key: string): number | undefined {
  if (key === "Home") return dockLimits[side].min;
  if (key === "End") return dockLimits[side].max;
  if (key !== "ArrowLeft" && key !== "ArrowRight") return;
  const positive = key === (side === "left" ? "ArrowRight" : "ArrowLeft");
  return fittedWidth(side, width + (positive ? 1 : -1) * (side === "left" ? 36 : 10));
}
