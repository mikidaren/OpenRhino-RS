import { describe, expect, it } from "vitest";
import { clampFloat, dockTarget, movedBeyondSlop, parseDock } from "./rhinoOsnapDock";

describe("OSnap dock moves", () => {
  const left = { left: 0, top: 440, right: 76, bottom: 496 };
  const bottom = { left: 0, top: 974, right: 1600, bottom: 1000 };
  it("takes only actual drop zones and rejects hidden/absent ones", () => {
    expect(dockTarget({ x: 40, y: 450 }, left, bottom)).toBe("left");
    expect(dockTarget({ x: 40, y: 400 }, left, bottom)).toBe("floating");
    expect(dockTarget({ x: 40, y: 450 }, null, bottom)).toBe("floating");
    expect(dockTarget({ x: 40, y: 974 }, left, bottom)).toBe("bottom");
  });
  it("ignores tiny pointer movements", () => {
    expect(movedBeyondSlop({ x: 30, y: 40 }, { x: 31, y: 43 })).toBe(false);
    expect(movedBeyondSlop({ x: 30, y: 40 }, { x: 34, y: 45 })).toBe(true);
  });
  it("keeps the floating palette accessible after viewport resize", () => {
    expect(clampFloat({ x: 600, y: -3 }, { width: 210, height: 160 }, { width: 400, height: 320 }))
      .toEqual({ x: 182, y: 8 });
    expect(clampFloat({ x: 600, y: 500 }, { width: 500, height: 400 }, { width: 400, height: 320 }))
      .toEqual({ x: 8, y: 8 });
  });
  it("restores only valid persisted placement", () => {
    expect(parseDock('{"mode":"left"}')).toEqual({ mode: "left" });
    expect(parseDock('{"mode":"floating","x":23,"y":56,"folded":true}'))
      .toEqual({ mode: "floating", x: 23, y: 56, folded: true });
    for (const corrupt of [null, "[", '{"mode":"overlay"}', '{"mode":"floating","x":1e999,"y":40}'])
      expect(parseDock(corrupt)).toEqual({ mode: "bottom" });
  });
});
