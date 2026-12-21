import { afterEach, expect, it, vi } from "vitest";
import { createTooltipTiming, tooltipTitle, placeTooltip } from "./rhinoTooltipTiming";

afterEach(() => vi.useRealTimers());

it("opens immediately and expands after one second without mouse motion", () => {
  vi.useFakeTimers();
  const publish = vi.fn();
  const tip = createTooltipTiming(publish);
  tip.enter("trigger");
  expect(publish.mock.lastCall).toEqual(["label"]);
  vi.advanceTimersByTime(999);
  expect(publish.mock.lastCall).toEqual(["label"]);
  tip.motion();
  vi.advanceTimersByTime(999);
  expect(publish.mock.lastCall).toEqual(["label"]);
  vi.advanceTimersByTime(1);
  expect(publish.mock.lastCall).toEqual(["detail"]);
  tip.destroy();
  expect(vi.getTimerCount()).toBe(0);
});

it("retains the card when crossing it, and dismisses 150ms after leaving both targets", () => {
  vi.useFakeTimers();
  const publish = vi.fn();
  const tip = createTooltipTiming(publish);
  tip.enter("trigger");
  tip.leave("trigger");
  vi.advanceTimersByTime(149);
  expect(publish.mock.lastCall).toEqual(["label"]);
  tip.enter("card");
  vi.advanceTimersByTime(1);
  expect(publish.mock.lastCall).toEqual(["label"]);
  tip.leave("card");
  vi.advanceTimersByTime(149);
  expect(publish.mock.lastCall).toEqual(["label"]);
  vi.advanceTimersByTime(1);
  expect(publish.mock.lastCall).toEqual(["hidden"]);
});

it("does not expand while outside and does not dismiss on pointer exit while keyboard focus remains", () => {
  vi.useFakeTimers();
  const publish = vi.fn();
  const tip = createTooltipTiming(publish);
  tip.enter("trigger");
  vi.advanceTimersByTime(950);
  tip.leave("trigger");
  vi.advanceTimersByTime(60);
  expect(publish.mock.lastCall).toEqual(["label"]);
  tip.enter("focus");
  tip.enter("trigger");
  tip.leave("trigger");
  vi.advanceTimersByTime(999);
  expect(publish.mock.lastCall).toEqual(["label"]);
  vi.advanceTimersByTime(1);
  expect(publish.mock.lastCall).toEqual(["detail"]);
  tip.dismiss();
  expect(publish.mock.lastCall).toEqual(["hidden"]);
  expect(vi.getTimerCount()).toBe(0);
});

it("formats only the English name or a bilingual label and a separate localized planned marker", () => {
  expect(tooltipTitle("InterpCrv", "内插点曲线", false, false)).toBe("InterpCrv");
  expect(tooltipTitle("InterpCrv", "内插点曲线", true, false)).toBe("内插点曲线 | InterpCrv");
  expect(tooltipTitle("Zebra", "斑马纹", true, true)).toBe("斑马纹 | Zebra（规划中）");
  expect(tooltipTitle("Zebra", undefined, false, true)).toBe("Zebra (Planned)");
});

it("positions in measured CSS pixels and flips the card above an anchor at the lower-right", () => {
  expect(placeTooltip({left: 20, top: 15, bottom: 45}, {width: 100, height: 50}, 300, 300))
    .toEqual({left: 20, top: 51});
  expect(placeTooltip({left: 295, top: 270, bottom: 290}, {width: 110, height: 100}, 320, 300))
    .toEqual({left: 202, top: 164});
});
