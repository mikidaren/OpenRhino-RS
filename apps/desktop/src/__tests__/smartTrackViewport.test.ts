import { describe, expect, it } from "vitest";
import {
  MAX_SMART_POINTS,
  SMART_TRACK_CYAN_HEX,
  SMART_TRACK_DWELL_MS,
  SMART_TRACK_WHITE_HEX,
  SmartPointDwellTracker,
  buildSmartTrackGuideSegments,
  clearSmartPoints,
  computeSmartTrackSnap,
  registerSmartPoint,
  resolveSmartTrackPoint,
  smartTrackGuideSegmentPositions,
  smartTrackHudLabel,
} from "../viewport/smartTrack";
import type { Pt, SmartPoint } from "../viewport/smartTrack";

function sp(id: string, point: Pt, extra: Partial<SmartPoint> = {}): SmartPoint {
  return { id, point, ...extra };
}

describe("SmartTrack viewport dwell registration", () => {
  it("registers a SmartPoint only after ~350ms of continuous hover dwell", () => {
    expect(SMART_TRACK_DWELL_MS).toBe(350);
    const tracker = new SmartPointDwellTracker();
    const candidate = sp("a", [0, 0, 0], { kind: "end" });
    expect(tracker.consider(candidate, 1000)).toBeNull();
    expect(tracker.consider(candidate, 1200)).toBeNull();
    expect(tracker.consider(candidate, 1349)).toBeNull();
    const registered = tracker.consider(candidate, 1350);
    expect(registered?.point).toEqual([0, 0, 0]);
    // Same point again is not re-registered by the dwell tracker.
    expect(tracker.consider(candidate, 2000)).toBeNull();
  });

  it("resets the dwell timer when the hovered candidate moves away", () => {
    const tracker = new SmartPointDwellTracker();
    expect(tracker.consider(sp("a", [0, 0, 0]), 0)).toBeNull();
    expect(tracker.consider(sp("b", [10, 0, 0]), 300)).toBeNull();
    // 349ms after switching to b: not yet; 350ms: registers b.
    expect(tracker.consider(sp("b", [10, 0, 0]), 649)).toBeNull();
    expect(tracker.consider(sp("b", [10, 0, 0]), 650)?.point).toEqual([10, 0, 0]);
    tracker.reset();
    expect(tracker.pendingSince).toBeNull();
    expect(tracker.consider(sp("a", [0, 0, 0]), 1000)).toBeNull();
    expect(tracker.consider(sp("a", [0, 0, 0]), 1350)?.point).toEqual([0, 0, 0]);
  });
});

describe("SmartTrack viewport point list (FIFO cap + duplicates)", () => {
  it("caps SmartPoints at 8 and evicts the oldest (FIFO)", () => {
    let points: SmartPoint[] = [];
    for (let i = 0; i < 10; i += 1) {
      points = registerSmartPoint(points, sp(`p${i}`, [i * 10, 0, 0]));
    }
    expect(points).toHaveLength(MAX_SMART_POINTS);
    expect(points.map((p) => p.id)).toEqual(["p2", "p3", "p4", "p5", "p6", "p7", "p8", "p9"]);
  });

  it("suppresses duplicates by proximity and by id (Ctrl re-press)", () => {
    let points = registerSmartPoint([], sp("a", [5, 5, 0]), MAX_SMART_POINTS);
    points = registerSmartPoint(points, sp("other", [5.00005, 5, 0]), MAX_SMART_POINTS);
    expect(points).toHaveLength(1);
    expect(points[0]?.id).toBe("a");
    // Same id at a new location replaces/moves instead of duplicating id.
    points = registerSmartPoint(points, sp("a", [20, 0, 0]), MAX_SMART_POINTS);
    expect(points).toHaveLength(1);
    expect(points[0]?.point).toEqual([20, 0, 0]);
  });

  it("toggle-off reset: resolve passes the raw point through and clear empties the list", () => {
    const points = [sp("a", [0, 0, 0])];
    const off = resolveSmartTrackPoint({
      cursor: [10, 0.3, 0],
      smartPoints: points,
      enabled: false,
      snapTolerance: 1,
    });
    expect(off.snapped).toBe(false);
    expect(off.smartTrack).toBeNull();
    expect(off.point).toEqual([10, 0.3, 0]);
    expect(clearSmartPoints()).toEqual([]);
    expect(
      resolveSmartTrackPoint({ cursor: [10, 0.3, 0], smartPoints: [], enabled: true, snapTolerance: 1 }).snapped,
    ).toBe(false);
  });
});

describe("SmartTrack viewport guide segments + colors", () => {
  it("builds finite 3D guide segments matching the winning guide start/end", () => {
    const r = computeSmartTrackSnap([10, 0.3, 0], [sp("a", [0, 0, 0])], { snapTolerance: 1 });
    expect(r.snapped).toBe(true);
    const segments = buildSmartTrackGuideSegments(r.guides);
    expect(segments).toHaveLength(r.guides.length);
    expect(segments[0]?.start).toEqual(r.guides[0]?.start);
    expect(segments[0]?.end).toEqual(r.guides[0]?.end);
    for (const v of [...segments[0]!.start, ...segments[0]!.end]) expect(Number.isFinite(v)).toBe(true);
    const positions = smartTrackGuideSegmentPositions(r.guides);
    expect(positions).toHaveLength(segments.length * 6);
    expect(positions.slice(0, 3)).toEqual(segments[0]?.start);
    expect(positions.slice(3, 6)).toEqual(segments[0]?.end);
  });

  it("emits two guide segments for an intersection snap (cyan + white pair)", () => {
    expect(SMART_TRACK_CYAN_HEX).toBe("#22d3ee");
    expect(SMART_TRACK_WHITE_HEX).toBe("#f8fafc");
    const r = computeSmartTrackSnap(
      [10.2, 0.3, 0],
      [sp("a", [0, 0, 0]), sp("b", [10, 10, 0])],
      { snapTolerance: 1 },
    );
    expect(r.kind).toBe("intersection");
    expect(buildSmartTrackGuideSegments(r.guides)).toHaveLength(2);
    expect(smartTrackGuideSegmentPositions(r.guides)).toHaveLength(12);
  });
});

describe("SmartTrack viewport priority resolution + HUD labels", () => {
  it("maps snap kinds to the Ortho/Polar/Ext/Int HUD labels", () => {
    expect(smartTrackHudLabel("orthogonal-x")).toBe("SmartTrack Ortho");
    expect(smartTrackHudLabel("orthogonal-y")).toBe("SmartTrack Ortho");
    expect(smartTrackHudLabel("orthogonal-z")).toBe("SmartTrack Ortho");
    expect(smartTrackHudLabel("polar")).toBe("SmartTrack Polar");
    expect(smartTrackHudLabel("extension")).toBe("SmartTrack Ext");
    expect(smartTrackHudLabel("intersection")).toBe("SmartTrack Int");
    expect(smartTrackHudLabel("none")).toBe("");
  });

  it("resolves Ortho snaps with the Ortho label", () => {
    const r = resolveSmartTrackPoint({
      cursor: [10, 0.3, 0],
      smartPoints: [sp("a", [0, 0, 0])],
      enabled: true,
      snapTolerance: 1,
    });
    expect(r.snapped).toBe(true);
    expect(r.smartTrack?.kind).toBe("orthogonal-x");
    expect(r.point).toEqual([10, 0, 0]);
    expect(smartTrackHudLabel(r.smartTrack!)).toBe("SmartTrack Ortho");
  });

  it("resolves Polar snaps with the Polar label", () => {
    const r = resolveSmartTrackPoint({
      cursor: [6.9295, 7.2125, 0],
      smartPoints: [sp("a", [0, 0, 0])],
      enabled: true,
      snapTolerance: 0.5,
      polarStepDeg: 45,
    });
    expect(r.snapped).toBe(true);
    expect(r.smartTrack?.kind).toBe("polar");
    expect(r.smartTrack?.angleDeg).toBeCloseTo(45, 4);
    expect(smartTrackHudLabel(r.smartTrack!)).toBe("SmartTrack Polar");
  });

  it("gives Intersection priority over single-ray Ortho/Polar projections", () => {
    const r = resolveSmartTrackPoint({
      cursor: [10.2, 0.3, 0],
      smartPoints: [sp("a", [0, 0, 0]), sp("b", [10, 10, 0])],
      enabled: true,
      snapTolerance: 1,
    });
    expect(r.smartTrack?.kind).toBe("intersection");
    expect(r.point[0]).toBeCloseTo(10, 6);
    expect(r.point[1]).toBeCloseTo(0, 6);
    expect(smartTrackHudLabel(r.smartTrack!)).toBe("SmartTrack Int");
  });

  it("an exact OSnap point wins over SmartTrack guides", () => {
    const r = resolveSmartTrackPoint({
      cursor: [10, 0.3, 0],
      osnapPoint: [10, 0, 0],
      smartPoints: [sp("a", [0, 0, 0])],
      enabled: true,
      snapTolerance: 1,
    });
    expect(r.smartTrack).toBeNull();
    expect(r.point).toEqual([10, 0, 0]);
  });

  it("resolves line-extension snaps with the Ext label", () => {
    const r = resolveSmartTrackPoint({
      cursor: [13.788, 14.212, 0],
      smartPoints: [sp("a", [0, 0, 0]), sp("b", [10, 10, 0])],
      enabled: true,
      snapTolerance: 0.5,
    });
    expect(r.smartTrack?.kind).toBe("extension");
    expect(smartTrackHudLabel(r.smartTrack!)).toBe("SmartTrack Ext");
  });
});
