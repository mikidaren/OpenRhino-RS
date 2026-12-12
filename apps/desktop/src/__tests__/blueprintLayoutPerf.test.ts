import { describe, expect, it } from "vitest";
import {
  READABILITY_NODE_WIDTH,
  computeNodeDepths,
  dagHierarchicalLayout,
} from "../core/blueprint/blueprintReadability";
import type { NodeInstance, Wire } from "../types/blueprint";

/**
 * Runtime regression for the large-graph layout path.
 *
 * computeNodeDepths used to relax every edge repeatedly (up to V full
 * scans, O(V·E)) — a reversed chain is its worst case. These sizes make
 * that quadratic behaviour blow past the time bound, while the linear
 * Kahn pass finishes in a few milliseconds (the bound is deliberately
 * generous so slow CI does not flake).
 */

function makeNode(id: string, y = 0): NodeInstance {
  return { id, kind: "math.add", position: [0, y], params: {} };
}

function makeWire(id: string, from: string, to: string): Wire {
  return { id, from_node: from, from_pin: "out", to_node: to, to_pin: "in" };
}

describe("blueprint layout large-graph regression", () => {
  it("computes depths and layout for a 20k reversed chain in linear time", () => {
    const N = 20000;
    const nodes: NodeInstance[] = Array.from({ length: N }, (_, i) => makeNode(`n${i}`, i));
    // Edge order reversed so each old relaxation scan advanced the
    // frontier by a single node.
    const wires: Wire[] = Array.from({ length: N - 1 }, (_, k) => {
      const i = N - 2 - k;
      return makeWire(`w${i}`, `n${i}`, `n${i + 1}`);
    });

    const start = performance.now();
    const depths = computeNodeDepths(nodes, wires);
    const positions = dagHierarchicalLayout(nodes, wires);
    const elapsedMs = performance.now() - start;

    expect(depths.size).toBe(N);
    expect(depths.get("n0")).toBe(0);
    expect(depths.get("n12345")).toBe(12345);
    expect(depths.get(`n${N - 1}`)).toBe(N - 1);
    expect(positions.size).toBe(N);
    expect(positions.get(`n${N - 1}`)).toEqual([
      48 + (N - 1) * (READABILITY_NODE_WIDTH + 80),
      36,
    ]);
    expect(elapsedMs).toBeLessThan(2000);
  });

  it("lays out a large disconnected graph at depth 0 in one column", () => {
    const N = 12000;
    const nodes: NodeInstance[] = Array.from({ length: N }, (_, i) => makeNode(`iso${i}`, i));

    const depths = computeNodeDepths(nodes, []);
    expect(depths.size).toBe(N);
    expect(depths.get("iso0")).toBe(0);
    expect(depths.get(`iso${N - 1}`)).toBe(0);

    const positions = dagHierarchicalLayout(nodes, [], { heightForNode: () => 100 });
    expect(positions.size).toBe(N);
    expect(positions.get("iso0")).toEqual([48, 36]);
    expect(positions.get(`iso${N - 1}`)).toEqual([48, 36 + (N - 1) * (100 + 52)]);
  });

  it("terminates with finite depths on a large cycle", () => {
    const N = 8000;
    const nodes: NodeInstance[] = Array.from({ length: N }, (_, i) => makeNode(`c${i}`, i));
    const wires: Wire[] = Array.from({ length: N }, (_, i) =>
      makeWire(`w${i}`, `c${i}`, `c${(i + 1) % N}`),
    );

    const start = performance.now();
    const depths = computeNodeDepths(nodes, wires);
    const positions = dagHierarchicalLayout(nodes, wires);
    const elapsedMs = performance.now() - start;

    expect(depths.size).toBe(N);
    // Cycle is broken at the first node in input order.
    expect(depths.get("c0")).toBe(0);
    expect(depths.get("c1")).toBe(1);
    expect(depths.get(`c${N - 1}`)).toBe(N - 1);
    for (const [id, depth] of depths) {
      expect(Number.isFinite(depth)).toBe(true);
      const [x, y] = positions.get(id) ?? [NaN, NaN];
      expect(Number.isFinite(x)).toBe(true);
      expect(Number.isFinite(y)).toBe(true);
    }
    expect(positions.size).toBe(N);
    expect(elapsedMs).toBeLessThan(2000);
  });

  it("preserves longest-path semantics with duplicate/self/missing wires", () => {
    const nodes: NodeInstance[] = ["a", "b", "c", "d", "iso"].map((id, i) => makeNode(id, i));
    const wires: Wire[] = [
      makeWire("w1", "a", "b"),
      makeWire("w2", "a", "c"),
      makeWire("w3", "b", "d"),
      makeWire("w4", "c", "d"),
      makeWire("w5", "a", "b"), // duplicate edge must not inflate depth
      makeWire("w6", "b", "b"), // self-loop ignored
      makeWire("w7", "a", "missing"), // unknown target ignored
      makeWire("w8", "missing", "d"), // unknown source ignored
    ];

    const depths = computeNodeDepths(nodes, wires);
    expect(depths.get("a")).toBe(0);
    expect(depths.get("b")).toBe(1);
    expect(depths.get("c")).toBe(1);
    expect(depths.get("d")).toBe(2);
    expect(depths.get("iso")).toBe(0);

    const positions = dagHierarchicalLayout(nodes, wires, { heightForNode: () => 100 });
    expect(positions.get("d")?.[0]).toBe(48 + 2 * (READABILITY_NODE_WIDTH + 80));
  });
});
