import { Group } from "three";
import { describe, expect, it, vi } from "vitest";
import { DEFAULT_AIDS } from "../app/constants";
import { startInteractiveSession } from "../rhino/interactive";
import type { SnapHit } from "../types/blueprint";
import { WORLD_TOP_CPLANE } from "./cplane";
import { createRhinoElevatorLock } from "./rhinoPointModifiers";
import { createViewportSmartTrack } from "./viewportSmartTrack";

function makeSmartTrackFixture() {
  const aids = { ...DEFAULT_AIDS, smartTrack: true };
  const session = startInteractiveSession("Line", {}, []);
  const group = new Group();
  const showHud = vi.fn();
  const current = {
    point: [2, 3, 5] as [number, number, number],
    snap: { kind: "End", point: [2, 3, 5] } as SnapHit | null,
    aids,
    session,
    gridAdjusted: undefined as true | undefined,
  };
  const controller = createViewportSmartTrack({
    enabled: () => aids.smartTrack,
    session: () => session,
    aids: () => aids,
    lastHover: () => current,
    activePane: () => "perspective",
    pane: () => undefined,
    overlay: () => group,
    showHud,
    now: () => 0,
    schedule: () => 1,
    cancelScheduled: () => {},
  });
  return { controller, current, group, showHud };
}

describe("Rhino Ctrl Elevator Mode + SmartTrack coordination", () => {
  it("computes pointAtOffset and invalidates current() on session, pane, or revision change", () => {
    const lock = createRhinoElevatorLock();
    const session = startInteractiveSession("Line", {}, []);
    const scope = {
      session,
      pane: "perspective" as const,
      plane: WORLD_TOP_CPLANE,
      revision: 1,
      layout: "single" as const,
    };
    expect(lock.begin(scope, [4, 5, 1])).toBe(true);
    const live = lock.current(() => scope);
    expect(live).toBeDefined();
    expect(live!.pointAtOffset(3)).toEqual([4, 5, 4]);
    expect(live!.pointAtOffset(-1.5)).toEqual([4, 5, -0.5]);
    expect(live!.pointAtOffset(NaN)).toBeUndefined();

    // Changing revision drops the lock.
    expect(lock.current(() => ({ ...scope, revision: 2 }))).toBeUndefined();
    expect(lock.pane()).toBeUndefined();
  });

  it("registerHovered returns the new ID once, null on duplicate, and removePoint removes only that point", () => {
    const f = makeSmartTrackFixture();
    const firstId = f.controller.registerHovered();
    expect(firstId).toBeTruthy();
    expect(f.controller.registerHovered()).toBeNull();

    f.current.point = [10, 0, 8];
    f.current.snap = { kind: "End", point: [10, 0, 8] };
    const secondId = f.controller.registerHovered();
    expect(secondId).toBeTruthy();
    expect(secondId).not.toBe(firstId);
    expect(f.group.children.filter((c) => c.name.startsWith("smarttrack_ring_"))).toHaveLength(2);

    // Removing the transient Ctrl point preserves the earlier SmartPoint.
    expect(f.controller.removePoint(secondId!, "perspective")).toBe(true);
    expect(f.controller.removePoint(secondId!, "perspective")).toBe(false);
    expect(f.group.children.filter((c) => c.name.startsWith("smarttrack_ring_"))).toHaveLength(1);
    expect(f.group.getObjectByName("smarttrack_ring_0")?.position.toArray()).toEqual([2, 3, 5]);
  });

  it("alignElevation snaps to an existing SmartPoint Z, renders guide line, and skips base point", () => {
    const f = makeSmartTrackFixture();
    // Register a SmartPoint at Z = 5.
    f.controller.registerHovered();
    // Register a SmartPoint coinciding with base (0, 0, 0).
    f.current.point = [0, 0, 0];
    f.current.snap = { kind: "End", point: [0, 0, 0] };
    f.controller.registerHovered();

    // Near Z = 0 (coinciding with base) should NOT snap to the base SmartPoint.
    expect(
      f.controller.alignElevation([0, 0, 0], [0, 0, 1], [0, 0, 0.2], "perspective", "en", "m"),
    ).toBeNull();

    // Near Z = 5 should snap to Z = 5 and render a horizontal guide line.
    const zhHit = f.controller.alignElevation([0, 0, 0], [0, 0, 1], [0, 0, 4.7], "perspective", "zh-CN", "m");
    expect(zhHit).not.toBeNull();
    expect(zhHit!.point).toEqual([0, 0, 5]);
    expect(zhHit!.anchor).toEqual([2, 3, 5]);
    expect(zhHit!.delta).toBe(5);
    expect(f.group.getObjectByName("smarttrack_guide_0")).toBeDefined();
    expect(f.showHud).toHaveBeenLastCalledWith({
      label: expect.stringContaining("电梯 · 智能追踪高程 (ΔZ +5 m)"),
    });

    const enHit = f.controller.alignElevation([0, 0, 0], [0, 0, 1], [0, 0, 5.1], "perspective", "en", "mm");
    expect(enHit?.point).toEqual([0, 0, 5]);
    expect(f.showHud).toHaveBeenLastCalledWith({
      label: expect.stringContaining("Elevator · SmartTrack Z (ΔZ +5000 mm)"),
    });
  });

  it("showElevatorHud formats signed ΔZ in m and mm for both free tracking and OSnap transfer", () => {
    const f = makeSmartTrackFixture();
    f.controller.showElevatorHud(3.5, "perspective", "zh-CN", "m");
    expect(f.showHud).toHaveBeenLastCalledWith({
      label: "电梯模式 · ΔZ +3.5 m（点选或输入高度）",
    });

    f.controller.showElevatorHud(-1.5, "perspective", "en", "mm", "End");
    expect(f.showHud).toHaveBeenLastCalledWith({
      label: "Elevator · End (ΔZ -1500 mm)",
    });

    f.controller.showElevatorHud(0, "perspective", "en", "m");
    expect(f.showHud).toHaveBeenLastCalledWith({
      label: "Elevator · ΔZ 0 m (click or type height)",
    });
  });
});
