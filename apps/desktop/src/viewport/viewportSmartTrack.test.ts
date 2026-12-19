import { Group, OrthographicCamera, Vector3 } from "three";
import { describe, expect, it, vi } from "vitest";
import { DEFAULT_AIDS } from "../app/constants";
import { startInteractiveSession } from "../rhino/interactive";
import type { SnapHit } from "../types/blueprint";
import { WORLD_TOP_CPLANE } from "./cplane";
import { queryViewportOsnap } from "./viewportOsnapQuery";
import { createViewportSmartTrack } from "./viewportSmartTrack";

function setup() {
  let now = 0, nextTimer = 0;
  const timers = new Map<number, { at: number; work: () => void }>();
  const advance = (time: number) => {
    now = time;
    for (const [id, timer] of timers) {
      if (timer.at > now) continue;
      timers.delete(id);
      timer.work();
    }
  };
  let aids = { ...DEFAULT_AIDS, smartTrack: true };
  let session = startInteractiveSession("Line", {}, []);
  const group = new Group();
  const showHud = vi.fn();
  const end: SnapHit = { kind: "End", point: [1, 2, 0] };
  const current = { point: end.point, snap: end as SnapHit | null, aids, session, gridAdjusted: undefined as true | undefined };
  const controller = createViewportSmartTrack({
    enabled: () => aids.smartTrack,
    session: () => session,
    aids: () => aids,
    lastHover: () => current,
    activePane: () => "top",
    pane: () => undefined,
    overlay: () => group,
    showHud,
    now: () => now,
    schedule: (work, delay) => {
      timers.set(++nextTimer, { at: now + delay, work });
      return nextTimer;
    },
    cancelScheduled: timer => { timers.delete(timer); },
  });
  return {
    controller, advance, current, group, showHud, timers, end,
    guide: () => controller.guide(current, "top", WORLD_TOP_CPLANE, WORLD_TOP_CPLANE, "en"),
    changeSession: () => { session = startInteractiveSession("Line", {}, []); },
    changeAids: () => { aids = { ...aids }; },
  };
}

describe("viewport guidance ownership", () => {
  it("registers a stationary endpoint only after the pending dwell, then clears overlay and HUD", () => {
    const s = setup();
    expect(s.guide()).toBeNull();
    expect(s.timers.size).toBe(1);
    s.advance(350);
    expect(s.group.children).toHaveLength(0);
    s.advance(351);
    expect(s.group.children.map(o => o.name)).toEqual(["smarttrack_ring_0", "smarttrack_dot_0"]);
    s.controller.clearPoints();
    expect(s.group.children).toHaveLength(0);
    expect(s.showHud).toHaveBeenLastCalledWith(null);
  });

  it.each(["session", "aids"] as const)("refuses cached dwell and Ctrl registration after changing %s identity", which => {
    const s = setup();
    s.guide();
    if (which === "session") s.changeSession();
    else s.changeAids();
    s.advance(351);
    s.controller.registerHovered();
    expect(s.group.children).toHaveLength(0);
  });

  it("Grid-off retires only grid point guidance and the pending timer", () => {
    const s = setup();
    s.controller.registerHovered();
    s.current.point = [4, 5, 0];
    s.current.snap = null;
    s.current.gridAdjusted = true;
    s.controller.registerHovered();
    expect(s.group.children).toHaveLength(4);
    s.current.snap = s.end;
    s.guide();
    expect(s.timers.size).toBe(1);
    s.controller.resetGrid(false, "top");
    expect(s.timers.size).toBe(0);
    expect(s.group.children).toHaveLength(2);
    expect(s.group.children[0]?.position.toArray()).toEqual([1, 2, 0]);
  });

  it("face-local OSnap cannot borrow a scene Near segment or call its certificate", () => {
    const camera = new OrthographicCamera(-5, 5, 5, -5, .1, 100);
    camera.position.set(0, 0, 15);
    const inputs: Parameters<typeof queryViewportOsnap>[3] = {
      aids: { ...DEFAULT_AIDS, osnap: true, osnapFilters: {
        end: false, near: true, point: false, mid: false, cen: false, int: false,
        perp: false, tan: false, quad: false, grid: false,
      } },
      panes: new Map([["top", { camera, target: new Vector3() }]]),
      canvasWrapEl: { getBoundingClientRect: () => ({ left: 0, top: 0, width: 1000, height: 1000 }) } as HTMLDivElement,
      layout: "single",
      options: undefined,
      candidates: [],
      segments: [{ a: [-2, 0, 0], b: [2, 0, 0], closedCurve: false }],
    };
    const certificate = vi.fn(() => undefined);
    expect(queryViewportOsnap(500, 500, "top", inputs, undefined, certificate)).toMatchObject({ kind: "Near", point: [0, 0, 0] });
    expect(certificate).toHaveBeenCalledTimes(1);
    expect(queryViewportOsnap(500, 500, "top", inputs, [], certificate)).toBeNull();
    expect(certificate).toHaveBeenCalledTimes(1);
  });
});
