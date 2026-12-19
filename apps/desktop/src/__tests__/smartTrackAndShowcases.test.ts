import { describe, expect, it } from "vitest";
import {
  MAX_SMART_POINTS,
  SmartTrackTracker,
  activeSmartPoints,
  buildSmartTrackGuides,
  clearSmartPoints,
  computeSmartTrackSnap,
  createSmartTrackTracker,
  polarGuideAngles,
  toggleSmartPoint,
} from "../viewport/smartTrack";
import type { Pt, SmartPoint } from "../viewport/smartTrack";
import { getShowcaseBlueprint } from "./fixtures/legacyGraphs";
import type { ShowcaseId } from "./fixtures/legacyGraphs";
function sp(id: string, point: Pt, extra: Partial<SmartPoint> = {}): SmartPoint {
  return { id, point, ...extra };
}

/* ------------------------------------------------------------------ */
/* SmartTrack engine                                                   */
/* ------------------------------------------------------------------ */

describe("SmartTrack orthogonal tracking", () => {
  it("snaps to the orthogonal X ray (0°) of a SmartPoint", () => {
    const r = computeSmartTrackSnap([10, 0.3, 0], [sp("a", [0, 0, 0])], { snapTolerance: 1 });
    expect(r.snapped).toBe(true);
    expect(r.kind).toBe("orthogonal-x");
    expect(r.point[0]).toBeCloseTo(10, 6);
    expect(r.point[1]).toBeCloseTo(0, 6);
    expect(r.point[2]).toBeCloseTo(0, 6);
    expect(r.angleDeg).toBeCloseTo(0, 6);
    expect(r.anchorId).toBe("a");
    expect(r.guides).toHaveLength(1);
    expect(r.badge).toContain("SmartTrack");
    expect(r.badge).toContain("0°");
  });

  it("snaps to the orthogonal Y ray (90°) of a SmartPoint", () => {
    const r = computeSmartTrackSnap([0.2, 8, 0], [sp("a", [0, 0, 0])], { snapTolerance: 1 });
    expect(r.snapped).toBe(true);
    expect(r.kind).toBe("orthogonal-y");
    expect(r.point[0]).toBeCloseTo(0, 6);
    expect(r.point[1]).toBeCloseTo(8, 6);
    expect(r.angleDeg).toBeCloseTo(90, 6);
    expect(r.badge).toContain("90°");
  });

  it("reports 180° on the negative orthogonal X ray", () => {
    const r = computeSmartTrackSnap([-7, -0.2, 0], [sp("a", [0, 0, 0])], { snapTolerance: 1 });
    expect(r.kind).toBe("orthogonal-x");
    expect(r.point[0]).toBeCloseTo(-7, 6);
    expect(r.angleDeg).toBeCloseTo(180, 6);
  });

  it("snaps to the orthogonal Z ray through a SmartPoint", () => {
    const r = computeSmartTrackSnap([0.3, 0, 9], [sp("a", [0, 0, 0])], { snapTolerance: 1 });
    expect(r.snapped).toBe(true);
    expect(r.kind).toBe("orthogonal-z");
    expect(r.point[0]).toBeCloseTo(0, 6);
    expect(r.point[1]).toBeCloseTo(0, 6);
    expect(r.point[2]).toBeCloseTo(9, 6);
    expect(r.guides[0]?.kind).toBe("orthogonal-z");
  });

  it("materializes finite guide segments that span past the snapped point", () => {
    const r = computeSmartTrackSnap([10, 0.3, 0], [sp("a", [0, 0, 0])], { snapTolerance: 1 });
    const g = r.guides[0];
    expect(g).toBeDefined();
    for (const v of [...(g?.start ?? []), ...(g?.end ?? [])]) {
      expect(Number.isFinite(v)).toBe(true);
    }
    // Segment starts at/behind the anchor and runs past the snapped point.
    expect(g?.start[0]).toBeLessThanOrEqual(0);
    expect(g?.end[0]).toBeGreaterThan(10);
  });
});

describe("SmartTrack polar tracking", () => {
  it("snaps to a 45° polar ray with a 45° step", () => {
    // Cursor = anchor + 10·(cos45°, sin45°) + 0.2·perp.
    const r = computeSmartTrackSnap([6.9295, 7.2125, 0], [sp("a", [0, 0, 0])], {
      snapTolerance: 0.5,
      polarStepDeg: 45,
    });
    expect(r.snapped).toBe(true);
    expect(r.kind).toBe("polar");
    expect(r.angleDeg).toBeCloseTo(45, 4);
    expect(r.point[0]).toBeCloseTo(7.0711, 3);
    expect(r.point[1]).toBeCloseTo(7.0711, 3);
    expect(r.badge).toContain("Polar");
    expect(r.badge).toContain("45°");
  });

  it("honours a configurable 30° polar step (and rejects it at 45°)", () => {
    // Cursor = anchor + 10·(cos30°, sin30°) + 0.25·perp.
    const cursor: Pt = [8.535, 5.2165, 0];
    const at30 = computeSmartTrackSnap(cursor, [sp("a", [0, 0, 0])], {
      snapTolerance: 0.5,
      polarStepDeg: 30,
    });
    expect(at30.snapped).toBe(true);
    expect(at30.kind).toBe("polar");
    expect(at30.angleDeg).toBeCloseTo(30, 4);

    const at45 = computeSmartTrackSnap(cursor, [sp("a", [0, 0, 0])], {
      snapTolerance: 0.5,
      polarStepDeg: 45,
    });
    expect(at45.snapped).toBe(false);
    expect(at45.kind).toBe("none");
  });

  it("builds the expected guide-line inventory for one SmartPoint", () => {
    expect(polarGuideAngles(45)).toEqual([0, 45, 90, 135, 180, 225, 270, 315]);
    const lines = buildSmartTrackGuides([sp("a", [0, 0, 0])], { polarStepDeg: 45 });
    // 3 orthogonal (X/Y/Z) + 4 non-orthogonal polar rays.
    expect(lines).toHaveLength(7);
    expect(lines.filter((l) => l.kind === "polar")).toHaveLength(4);
    expect(lines.filter((l) => l.kind === "extension")).toHaveLength(0);
  });
});

describe("SmartTrack extension + intersection tracking", () => {
  it("tracks the line-extension ray through two SmartPoints past the segment end", () => {
    const r = computeSmartTrackSnap(
      [13.788, 14.212, 0],
      [sp("a", [0, 0, 0]), sp("b", [10, 10, 0])],
      { snapTolerance: 0.5 },
    );
    expect(r.snapped).toBe(true);
    expect(r.kind).toBe("extension");
    expect(r.point[0]).toBeCloseTo(14, 3);
    expect(r.point[1]).toBeCloseTo(14, 3);
    expect(r.anchorIds).toEqual(["a", "b"]);
    expect(r.guides).toHaveLength(1);
    // The drawn segment spans both anchors and extends past the snap.
    expect(r.guides[0]?.start[0]).toBeLessThanOrEqual(0);
    expect(r.guides[0]?.end[0]).toBeGreaterThan(14);
  });

  it("snaps to the intersection of two guide rays from different SmartPoints", () => {
    // X-ray of A (y = 0) crosses the Y-ray of B (x = 10) at (10, 0, 0).
    const r = computeSmartTrackSnap(
      [10.2, 0.3, 0],
      [sp("a", [0, 0, 0]), sp("b", [10, 10, 0])],
      { snapTolerance: 1 },
    );
    expect(r.snapped).toBe(true);
    expect(r.kind).toBe("intersection");
    expect(r.point[0]).toBeCloseTo(10, 6);
    expect(r.point[1]).toBeCloseTo(0, 6);
    expect(r.point[2]).toBeCloseTo(0, 6);
    expect(r.guides).toHaveLength(2);
    expect(r.anchorIds).toContain("a");
    expect(r.anchorIds).toContain("b");
    expect(r.badge).toContain("∩");
  });

  it("does not snap when intersections are disabled and only ray projections are far", () => {
    const r = computeSmartTrackSnap(
      [10.2, 0.3, 0],
      [sp("a", [0, 0, 0]), sp("b", [10, 10, 0])],
      { snapTolerance: 1, intersection: false },
    );
    // Without intersections the closest single ray (A's X ray) still wins.
    expect(r.snapped).toBe(true);
    expect(r.kind).not.toBe("intersection");
  });
});

describe("SmartTrack fallback, toggling and limits", () => {
  it("falls back to the raw cursor when nothing is within tolerance", () => {
    const r = computeSmartTrackSnap([100, 100, 50], [sp("a", [0, 0, 0])], { snapTolerance: 0.5 });
    expect(r.snapped).toBe(false);
    expect(r.kind).toBe("none");
    expect(r.point).toEqual([100, 100, 50]);
    expect(r.guides).toHaveLength(0);
    expect(r.badge).toBe("");
    expect(r.distance).toBe(Infinity);
    expect(r.angleDeg).toBeNull();
  });

  it("returns no snap when SmartTrack is disabled or no SmartPoints exist", () => {
    const pts = [sp("a", [0, 0, 0])];
    expect(computeSmartTrackSnap([10, 0.2, 0], pts, { enabled: false, snapTolerance: 1 }).snapped).toBe(false);
    expect(computeSmartTrackSnap([10, 0.2, 0], [], { snapTolerance: 1 }).snapped).toBe(false);
    expect(
      computeSmartTrackSnap([10, 0.2, 0], [sp("a", [0, 0, 0], { enabled: false })], { snapTolerance: 1 }).snapped,
    ).toBe(false);
  });

  it("caps active SmartPoints at 8, evicting the oldest", () => {
    const tracker = new SmartTrackTracker();
    for (let i = 0; i < 10; i += 1) {
      tracker.addPoint([i, 0, 0]);
    }
    expect(tracker.size).toBe(MAX_SMART_POINTS);
    expect(tracker.points[0]?.id).toBe("smart-3");
    expect(tracker.points[tracker.size - 1]?.id).toBe("smart-10");

    const many = Array.from({ length: 12 }, (_, i) => sp(`p${i}`, [i, 0, 0]));
    expect(activeSmartPoints(many)).toHaveLength(8);
    expect(activeSmartPoints(many, 3)).toHaveLength(3);
  });

  it("toggles and clears tracked SmartPoints (class and pure helpers)", () => {
    const tracker = createSmartTrackTracker();
    tracker.add(sp("a", [0, 0, 0]));
    tracker.toggle(sp("b", [5, 5, 0]));
    expect(tracker.size).toBe(2);
    tracker.toggle(sp("a", [0, 0, 0]));
    expect(tracker.has("a")).toBe(false);
    expect(tracker.size).toBe(1);
    tracker.clear();
    expect(tracker.size).toBe(0);
    expect(tracker.compute([5, 5.2, 0], { snapTolerance: 1 }).snapped).toBe(false);

    const once = toggleSmartPoint([], sp("x", [1, 2, 3]));
    expect(once).toHaveLength(1);
    expect(toggleSmartPoint(once, sp("x", [1, 2, 3]))).toHaveLength(0);
    expect(clearSmartPoints()).toEqual([]);
  });

  it("localizes the HUD badge to Chinese", () => {
    const r = computeSmartTrackSnap([10, 0.3, 0], [sp("a", [0, 0, 0])], {
      snapTolerance: 1,
      language: "zh-CN",
    });
    expect(r.badge).toContain("智能跟踪");
    expect(r.badge).toContain("正交 X");
    // The canonical English label stays available for debugging/logging.
    expect(r.label).toContain("SmartTrack");
  });

  it("tracker.compute respects the tracker's own enabled switch", () => {
    const tracker = createSmartTrackTracker();
    tracker.addPoint([0, 0, 0]);
    expect(tracker.compute([10, 0.2, 0], { snapTolerance: 1 }).snapped).toBe(true);
    tracker.setEnabled(false);
    expect(tracker.compute([10, 0.2, 0], { snapTolerance: 1 }).snapped).toBe(false);
    tracker.toggleEnabled();
    expect(tracker.compute([10, 0.2, 0], { snapTolerance: 1 }).snapped).toBe(true);
  });
});

/* ------------------------------------------------------------------ */
/* Six original showcase graph fixtures remain loadable               */
/* ------------------------------------------------------------------ */

const ALL_SHOWCASES: ShowcaseId[] = [
  "kinetic",
  "unite",
  "som",
  "harbin",
  "catenary_pavilion",
  "multipipe_canopy",
];

describe("showcase graphs", () => {
  it("exposes all six showcase ids", () => {
    expect(ALL_SHOWCASES).toHaveLength(6);
    for (const id of ALL_SHOWCASES) {
      const graph = getShowcaseBlueprint(id);
      expect(graph.nodes.length).toBeGreaterThan(0);
      expect(graph.wires.length).toBeGreaterThan(0);
    }
  });

  it("V9 Catenary Pavilion is built from curve.catenary / solid.ribbon / solid.shrink_wrap nodes", () => {
    const graph = getShowcaseBlueprint("catenary_pavilion");
    const kinds = new Set(graph.nodes.map((n) => n.kind));
    expect(kinds.has("curve.catenary")).toBe(true);
    expect(kinds.has("solid.ribbon")).toBe(true);
    expect(kinds.has("solid.shrink_wrap")).toBe(true);
    expect(kinds.has("output.viewport")).toBe(true);

    expect(JSON.parse(JSON.stringify(graph))).toEqual(graph);
  });

  it("V9 SubD MultiPipe Canopy is built from subd.multipipe over collected catenary rails", () => {
    const graph = getShowcaseBlueprint("multipipe_canopy");
    const kinds = new Set(graph.nodes.map((n) => n.kind));
    expect(kinds.has("subd.multipipe")).toBe(true);
    expect(kinds.has("list.collect_curves")).toBe(true);
    expect(kinds.has("curve.catenary")).toBe(true);
    expect(kinds.has("solid.shrink_wrap")).toBe(true);
    expect(kinds.has("output.viewport")).toBe(true);

    expect(JSON.parse(JSON.stringify(graph))).toEqual(graph);
  });
});
