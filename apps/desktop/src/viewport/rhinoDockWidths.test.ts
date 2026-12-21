import { expect, it, vi } from "vitest";
import { DOCK_WIDTHS_KEY, createDockResize, loadDockWidths, nextDockWidth, saveDockWidths } from "./rhinoDockWidths";

it.each([1, 1.35, 1.5])("converts client X once at UI scale %s for both edge directions", (scale) => {
  const left = createDockResize("left", 76, 200, scale);
  const right = createDockResize("right", 280, 800, scale);
  const physically = scale / 1.35;
  expect(left.toWidth(200 + 17 * physically)).toBe(76);
  expect(left.toWidth(200 + 20 * physically)).toBe(112);
  expect(left.toWidth(200 + 60 * physically)).toBe(148);
  expect(right.toWidth(800 - 67 * physically)).toBe(347);
  expect(right.toWidth(1400)).toBe(220);
  expect(right.toWidth(100)).toBe(520);
});

it("ignores pointer jitter until four client pixels, without discarding initial motion", () => {
  const drag = createDockResize("right", 280, 100, 1.35);
  expect(drag.toWidth(97)).toBe(280);
  expect(drag.toWidth(96)).toBe(284);
  expect(drag.toWidth(98)).toBe(282);
});

it("offers boundary and edge-directed keyboard resizing", () => {
  expect(nextDockWidth("left", 76, "ArrowRight")).toBe(112);
  expect(nextDockWidth("left", 112, "ArrowLeft")).toBe(76);
  expect(nextDockWidth("right", 280, "ArrowLeft")).toBe(290);
  expect(nextDockWidth("right", 280, "ArrowRight")).toBe(270);
  expect(nextDockWidth("right", 280, "Home")).toBe(220);
  expect(nextDockWidth("left", 76, "End")).toBe(148);
  expect(nextDockWidth("right", 280, "Tab")).toBeUndefined();
});

it("validates stored preferences and reopens nominal widths without rewriting on read", () => {
  let raw: string | null = null;
  const storage = { getItem: vi.fn(() => raw), setItem: vi.fn((key: string, value: string) => {
    expect(key).toBe(DOCK_WIDTHS_KEY);
    raw = value;
  }) };
  expect(loadDockWidths(storage)).toEqual({ left: 76, right: 280 });
  raw = "{invalid";
  expect(loadDockWidths(storage)).toEqual({ left: 76, right: 280 });
  raw = '{"left":99,"right":999}';
  expect(loadDockWidths(storage)).toEqual({ left: 76, right: 520 });
  expect(storage.setItem).not.toHaveBeenCalled();
  saveDockWidths({ left: 112, right: 327 }, storage);
  expect(loadDockWidths(storage)).toEqual({ left: 112, right: 327 });
});
