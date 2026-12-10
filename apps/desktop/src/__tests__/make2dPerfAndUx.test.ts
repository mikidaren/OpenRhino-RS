import { describe, expect, it } from "vitest";
import { makeBox } from "../core/geometry/meshBuilders";
import {
  MAKE2D_GRID_RESOLUTION,
  ProjectedTriangleGrid,
  buildSheetSvg,
  computeMake2D,
  defaultLayoutSheet,
  projectedTriangleOccludes,
} from "../viewport/drafting";
import type { ProjectedTriangle } from "../viewport/drafting";
import {
  applyInteractivePoint,
  applyInteractiveTextInput,
  commitDefaultPrimitive,
  finishInteractiveSession,
  isDefaultCommitPrimitiveCommand,
  shouldCommitDefaultOnEmptyEnter,
  startInteractiveSession,
} from "../rhino/interactive";
import type { TriMeshData } from "../types/blueprint";

/* ---------------------------------------------------------------- helpers */

function boxAt(x: number, y: number, z: number, size = 2): TriMeshData {
  const mesh = makeBox(size, size, size, { x, y, z });
  mesh.name = `Box@${x},${y},${z}`;
  return mesh;
}

function multiBoxScene(count = 110): TriMeshData[] {
  const meshes: TriMeshData[] = [];
  const cols = 11;
  for (let i = 0; i < count; i++) {
    const cx = (i % cols) * 10;
    const cy = Math.floor(i / cols) * 10;
    meshes.push(boxAt(cx, cy, 0, 2));
  }
  return meshes;
}

function triangleCount(meshes: TriMeshData[]): number {
  return meshes.reduce((sum, m) => sum + Math.floor(m.indices.length / 3), 0);
}

function boundsOf(mesh: TriMeshData): { size: [number, number, number]; center: [number, number, number] } {
  const min = [Infinity, Infinity, Infinity];
  const max = [-Infinity, -Infinity, -Infinity];
  for (const p of mesh.positions) {
    for (let a = 0; a < 3; a++) {
      min[a] = Math.min(min[a] as number, p[a] as number);
      max[a] = Math.max(max[a] as number, p[a] as number);
    }
  }
  return {
    size: [max[0] - min[0], max[1] - min[1], max[2] - min[2]] as [number, number, number],
    center: [(max[0] + min[0]) / 2, (max[1] + min[1]) / 2, (max[2] + min[2]) / 2] as [number, number, number],
  };
}

/* ------------------------------------------------------- Make2D spatial grid */

describe("Make2D 64x64 spatial grid", () => {
  it("exposes a 64x64 grid and occludes only nearer covering triangles", () => {
    expect(MAKE2D_GRID_RESOLUTION).toBe(64);
    const tri: ProjectedTriangle = {
      points: [
        [0, 0],
        [10, 0],
        [0, 10],
      ],
      depths: [10, 10, 10],
    };
    const grid = new ProjectedTriangleGrid([tri]);
    expect(grid.resolution).toBe(64);
    expect(grid.cells).toHaveLength(64 * 64);
    // Inside the triangle and behind it (depth 0 < 10) -> occluded.
    expect(grid.isOccluded([1, 1], 0, 1e-6)).toBe(true);
    // Inside but in front of it (depth 20 > 10) -> visible.
    expect(grid.isOccluded([1, 1], 20, 1e-6)).toBe(false);
    // Outside the triangle -> visible.
    expect(grid.isOccluded([9, 9], 0, 1e-6)).toBe(false);
  });

  it("matches a brute-force linear scan on deterministic random triangles", () => {
    let seed = 123456789;
    const rand = (): number => {
      seed = (seed * 1103515245 + 12345) & 0x7fffffff;
      return seed / 0x7fffffff;
    };
    const triangles: ProjectedTriangle[] = [];
    for (let i = 0; i < 60; i++) {
      triangles.push({
        points: [
          [rand() * 100, rand() * 100],
          [rand() * 100, rand() * 100],
          [rand() * 100, rand() * 100],
        ],
        depths: [rand() * 20 - 10, rand() * 20 - 10, rand() * 20 - 10],
      });
    }
    const grid = new ProjectedTriangleGrid(triangles);
    const epsilon = 1e-6;
    for (let q = 0; q < 400; q++) {
      const point: [number, number] = [rand() * 110 - 5, rand() * 110 - 5];
      const depth = rand() * 24 - 12;
      const brute = triangles.some((t) => projectedTriangleOccludes(t, point, depth, epsilon));
      expect(grid.isOccluded(point, depth, epsilon)).toBe(brute);
    }
  });

  it("hides a fully covered box behind a nearer box in top view", () => {
    const front = boxAt(0, 0, 10, 4);
    const back = boxAt(0, 0, 0, 4);
    const frontOnly = computeMake2D([front], [], "top", true);
    const both = computeMake2D([front, back], [], "top", true);
    const bothNoHidden = computeMake2D([front, back], [], "top", false);
    // Every back-box edge is occluded by the front box: no new visible
    // segments appear, and the hidden count grows.
    expect(both.visibleCount).toBe(frontOnly.visibleCount);
    expect(both.hiddenCount).toBeGreaterThan(frontOnly.hiddenCount);
    expect(bothNoHidden.visibleCount).toBe(frontOnly.visibleCount);
    expect(bothNoHidden.curves.length).toBeGreaterThan(0);
  });

  it("runs a 1,200+ triangle multi-box scene cleanly in < 1000ms", () => {
    const meshes = multiBoxScene(110);
    expect(triangleCount(meshes)).toBeGreaterThanOrEqual(1200);
    // Warm-up so JIT compilation is not charged to the timed run.
    computeMake2D([meshes[0] as TriMeshData], [], "top", false);

    const started = performance.now();
    const out = computeMake2D(meshes, [], "top", true);
    const elapsed = performance.now() - started;

    expect(elapsed).toBeLessThan(1000);
    expect(out.visibleCount).toBeGreaterThan(0);
    expect(out.hiddenCount).toBeGreaterThan(0);
    expect(out.curves.length).toBeGreaterThan(0);
    for (const curve of out.curves) {
      expect(curve.points.length).toBeGreaterThanOrEqual(2);
      for (const p of curve.points) {
        expect(Number.isFinite(p.x)).toBe(true);
        expect(Number.isFinite(p.y)).toBe(true);
      }
    }
    expect(out.svg).toContain("<svg");
    expect(out.svg).toContain("<path");
    expect(out.dxf).toContain("SECTION");
    expect(out.dxf).toContain("LINE");
  });

  it("builds a LayoutSheetView SVG for a large scene in < 1000ms", () => {
    const meshes = multiBoxScene(110);
    const started = performance.now();
    const svg = buildSheetSvg(defaultLayoutSheet(), meshes, []);
    const elapsed = performance.now() - started;
    expect(elapsed).toBeLessThan(1000);
    expect(svg).toContain("<svg");
    expect(svg).toContain("<path");
  });
});

/* ------------------------------------------- empty-Enter default primitives */

const DEFAULT_PRIMITIVES = ["Box", "Sphere", "Cylinder", "Cone", "Torus", "Plane", "Circle", "Rectangle"] as const;

describe("empty-Enter / Finish default primitive commit (step 0)", () => {
  it("marks every listed primitive finishable-with-Enter at step 0 only", () => {
    for (const cmd of DEFAULT_PRIMITIVES) {
      expect(isDefaultCommitPrimitiveCommand(cmd)).toBe(true);
      const session = startInteractiveSession(cmd, {}, []);
      expect(session.stepIndex).toBe(0);
      expect(session.pickedPoints).toHaveLength(0);
      expect(session.canFinishWithEnter).toBe(true);
      expect(shouldCommitDefaultOnEmptyEnter(session)).toBe(true);
    }
    expect(isDefaultCommitPrimitiveCommand("Line")).toBe(false);
    expect(isDefaultCommitPrimitiveCommand("Move")).toBe(false);
  });

  it("commits the displayed default Box 10x10x10 on empty Enter (no 'Box cancelled.')", () => {
    const session = startInteractiveSession("Box", {}, []);
    expect(session.prompt).toBe("First corner of base:");
    const out = applyInteractiveTextInput(session, "", [0, 0, 0], "Default", []);
    expect(out.status).toBe("commit");
    expect(out.session).toBeNull();
    expect(out.logMessage).not.toContain("cancelled");
    expect(out.newMeshes).toHaveLength(1);
    const { size, center } = boundsOf(out.newMeshes?.[0] as TriMeshData);
    expect(size[0]).toBeCloseTo(10, 5);
    expect(size[1]).toBeCloseTo(10, 5);
    expect(size[2]).toBeCloseTo(10, 5);
    expect(center[0]).toBeCloseTo(0, 5);
    expect(center[1]).toBeCloseTo(0, 5);
    expect(center[2]).toBeCloseTo(0, 5);
  });

  it("commits a clean default for every listed primitive on empty Enter", () => {
    for (const cmd of DEFAULT_PRIMITIVES) {
      const session = startInteractiveSession(cmd, {}, []);
      const out = applyInteractiveTextInput(session, "", [0, 0, 0], "Default", []);
      expect(out.status).toBe("commit");
      expect(out.logMessage ?? "").not.toContain("cancelled");
      if (cmd === "Circle" || cmd === "Rectangle") {
        expect(out.newCurves).toHaveLength(1);
        const curve = out.newCurves?.[0];
        expect(curve).toBeDefined();
        const xs = (curve?.points ?? []).map((p) => p.x);
        const ys = (curve?.points ?? []).map((p) => p.y);
        const w = Math.max(...xs) - Math.min(...xs);
        const d = Math.max(...ys) - Math.min(...ys);
        if (cmd === "Circle") {
          expect(w).toBeCloseTo(10, 4); // diameter = 2R, R = 5
          expect(d).toBeCloseTo(10, 4);
        } else {
          expect(w).toBeCloseTo(10, 5);
          expect(d).toBeCloseTo(10, 5);
        }
      } else {
        expect(out.newMeshes).toHaveLength(1);
        const { size } = boundsOf(out.newMeshes?.[0] as TriMeshData);
        if (cmd === "Box") {
          expect(size).toEqual([expect.closeTo(10, 5), expect.closeTo(10, 5), expect.closeTo(10, 5)]);
        } else if (cmd === "Sphere" || cmd === "Cylinder" || cmd === "Cone") {
          expect(size[0]).toBeCloseTo(10, 4); // diameter, R = 5
          expect(size[1]).toBeCloseTo(10, 4);
          if (cmd !== "Sphere") expect(size[2]).toBeCloseTo(10, 4); // height
        } else if (cmd === "Torus") {
          expect(size[0]).toBeCloseTo(26, 4); // 2 * (major 10 + minor 3)
          expect(size[1]).toBeCloseTo(26, 4);
        } else if (cmd === "Plane") {
          expect(size[0]).toBeCloseTo(10, 5);
          expect(size[1]).toBeCloseTo(10, 5);
        }
      }
    }
  });

  it("commits the same default via Finish (finishInteractiveSession, the Enter/RMB button path)", () => {
    for (const cmd of DEFAULT_PRIMITIVES) {
      const session = startInteractiveSession(cmd, {}, []);
      const out = finishInteractiveSession(session, "Default");
      expect(out.status).toBe("commit");
      const geometry = (out.newMeshes?.length ?? 0) + (out.newCurves?.length ?? 0);
      expect(geometry).toBe(1);
    }
  });

  it("honors explicit positive options over the defaults", () => {
    const session = startInteractiveSession("Box", { Width: "20", Depth: "6", Height: "4" }, []);
    const out = commitDefaultPrimitive(session, "Default");
    expect(out.status).toBe("commit");
    const { size } = boundsOf(out.newMeshes?.[0] as TriMeshData);
    expect(size[0]).toBeCloseTo(20, 5);
    expect(size[1]).toBeCloseTo(6, 5);
    expect(size[2]).toBeCloseTo(4, 5);
  });

  it("does not default-commit after a point is picked, or for non-primitives (Escape/cancel path intact)", () => {
    // Step > 0: empty Enter at "Other corner..." still cancels cleanly
    // (Escape in the UI routes to cancelInteractiveSession, unchanged).
    const box = startInteractiveSession("Box", {}, []);
    const picked = applyInteractivePoint(box, [0, 0, 0], "Default", []);
    expect(picked.status).toBe("continue");
    expect(picked.session).not.toBeNull();
    expect(shouldCommitDefaultOnEmptyEnter(picked.session as never)).toBe(false);
    const finished = applyInteractiveTextInput(picked.session as never, "", [0, 0, 0], "Default", []);
    expect(finished.status).toBe("cancel");

    // Non-primitive at step 0: empty Enter still cancels as before.
    const line = startInteractiveSession("Line", {}, []);
    expect(line.canFinishWithEnter).toBe(false);
    const lineOut = applyInteractiveTextInput(line, "", [0, 0, 0], "Default", []);
    expect(lineOut.status).toBe("cancel");
    expect(lineOut.logMessage).toContain("cancelled");
  });

  it("still builds a Torus from picked center + major-radius points", () => {
    const session = startInteractiveSession("Torus", {}, []);
    const step1 = applyInteractivePoint(session, [0, 0, 0], "Default", []);
    expect(step1.status).toBe("continue");
    const done = applyInteractivePoint(step1.session as never, [10, 0, 0], "Default", []);
    expect(done.status).toBe("commit");
    const { size, center } = boundsOf(done.newMeshes?.[0] as TriMeshData);
    expect(size[0]).toBeCloseTo(26, 4);
    expect(center[0]).toBeCloseTo(0, 5);
    expect(center[2]).toBeCloseTo(0, 5);
  });
});
