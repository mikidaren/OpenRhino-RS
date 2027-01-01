import { describe, expect, it } from "vitest";
import {
  buildConnectedPinIndex,
  computeWheelZoom,
  isNodeInViewport,
  isWireInViewport,
  nodeWorldRect,
  rectsIntersect,
  visibleWorldRect,
  wireWorldRect,
} from "../core/blueprint/blueprintReadability";
import {
  anchorCacheKey,
  buildPinAnchorCache,
  computeFitTransform,
} from "../components/BlueprintCanvas";
import type { NodeInstance, NodeSpec, Wire } from "../types/blueprint";
// @ts-expect-error -- Vite ?raw import
import rawCanvasSource from "../components/BlueprintCanvas.tsx?raw";

/**
 * Large-graph wheel/pan perf regressions.
 *
 * The old canvas re-rendered the whole graph on every wheel event
 * (setZoom+setPan per event) and resolved pin connectivity by
 * rescanning all wires for every pin of every node
 * (O(nodes x pins x wires)) plus per-wire anchor walks. These tests pin
 * the pure replacements: cursor-anchored wheel math that can accumulate
 * across events between frames, O(1) connectivity/anchor caches, and
 * viewport rect tests that cull offscreen nodes/wires (bezier control
 * box included) while keeping edge-crossing geometry visible.
 */

function makeNode(id: string, x: number, y: number): NodeInstance {
  return { id, kind: "math.add", position: [x, y], params: {}, label: null };
}

function makeWire(id: string, from: string, to: string): Wire {
  return { id, from_node: from, from_pin: "out", to_node: to, to_pin: "in" };
}

function segment(source: string, startMarker: string, endMarker: string): string {
  const start = source.indexOf(startMarker);
  const end = start >= 0 ? source.indexOf(endMarker, start) : -1;
  expect(start, `missing marker ${startMarker}`).toBeGreaterThanOrEqual(0);
  expect(end, `missing marker ${endMarker} after ${startMarker}`).toBeGreaterThan(start);
  return source.slice(start, end);
}

/* ------------------------------------------------------------------ */
/* computeWheelZoom: same factor/clamps, cursor anchor invariant       */
/* ------------------------------------------------------------------ */

describe("computeWheelZoom (cursor-anchored, accumulatable)", () => {
  const pan = { x: 42, y: 34 };
  const cursor = { x: 400, y: 300 };

  it("keeps the world point under the cursor fixed when zooming in and out", () => {
    const wx = (cursor.x - pan.x) / 0.92;
    const wy = (cursor.y - pan.y) / 0.92;
    for (const deltaY of [-120, 120, -53, 37]) {
      const next = computeWheelZoom(pan, 0.92, cursor, deltaY);
      expect(next.zoom).toBeGreaterThan(0);
      expect((cursor.x - next.pan.x) / next.zoom).toBeCloseTo(wx, 9);
      expect((cursor.y - next.pan.y) / next.zoom).toBeCloseTo(wy, 9);
    }
  });

  it("preserves the historical exp factor and 0.22..2.6 clamps", () => {
    const zoomIn = computeWheelZoom(pan, 0.92, cursor, -120);
    expect(zoomIn.zoom).toBeCloseTo(Math.min(2.6, 0.92 * Math.exp(120 * 0.0012)), 12);
    expect(computeWheelZoom(pan, 2.5, cursor, -100000).zoom).toBe(2.6);
    expect(computeWheelZoom(pan, 0.25, cursor, 100000).zoom).toBe(0.22);
    // Clamped zoom still anchors at the cursor.
    const clamped = computeWheelZoom(pan, 2.5, cursor, -100000);
    expect((cursor.x - clamped.pan.x) / clamped.zoom).toBeCloseTo((cursor.x - pan.x) / 2.5, 9);
  });

  it("accumulating events in refs (between frames) keeps the anchor invariant", () => {
    // This is the runtime model of the canvas handler: each wheel event
    // folds into panRef/zoomRef immediately, React commits once a frame.
    let curPan = { ...pan };
    let curZoom = 0.92;
    const wx = (cursor.x - curPan.x) / curZoom;
    const wy = (cursor.y - curPan.y) / curZoom;
    for (let i = 0; i < 8; i++) {
      const next = computeWheelZoom(curPan, curZoom, cursor, -40);
      curPan = next.pan;
      curZoom = next.zoom;
    }
    expect(curZoom).toBeCloseTo(0.92 * Math.exp(8 * 40 * 0.0012), 9);
    expect((cursor.x - curPan.x) / curZoom).toBeCloseTo(wx, 9);
    expect((cursor.y - curPan.y) / curZoom).toBeCloseTo(wy, 9);
  });

  it("honours custom min/max zoom options", () => {
    expect(computeWheelZoom(pan, 1, cursor, -100000, { minZoom: 0.5, maxZoom: 1.5 }).zoom).toBe(1.5);
    expect(computeWheelZoom(pan, 1, cursor, 100000, { minZoom: 0.5, maxZoom: 1.5 }).zoom).toBe(0.5);
  });

  it("returns the input transform unchanged for degenerate input", () => {
    expect(computeWheelZoom(pan, 0.92, cursor, Number.NaN)).toEqual({ pan, zoom: 0.92 });
    expect(computeWheelZoom(pan, 0, cursor, -120)).toEqual({ pan, zoom: 0 });
    expect(computeWheelZoom(pan, Number.NaN, cursor, -120).zoom).toBeNaN();
  });
});

/* ------------------------------------------------------------------ */
/* visibleWorldRect + rect tests                                       */
/* ------------------------------------------------------------------ */

describe("visibleWorldRect / rectsIntersect", () => {
  it("maps container px to world rect at pan/zoom", () => {
    expect(visibleWorldRect({ x: 100, y: 50 }, 2, { width: 800, height: 600 })).toEqual({
      x: -50,
      y: -25,
      width: 400,
      height: 300,
    });
  });

  it("expands by overscan screen-px converted to world units", () => {
    expect(visibleWorldRect({ x: 100, y: 50 }, 2, { width: 800, height: 600 }, 100)).toEqual({
      x: -100,
      y: -75,
      width: 500,
      height: 400,
    });
  });

  it("returns null (render everything) for unknown viewports", () => {
    expect(visibleWorldRect({ x: 0, y: 0 }, 1, { width: 0, height: 600 })).toBeNull();
    expect(visibleWorldRect({ x: 0, y: 0 }, 1, { width: 800, height: 0 })).toBeNull();
    expect(visibleWorldRect({ x: 0, y: 0 }, 0, { width: 800, height: 600 })).toBeNull();
    expect(visibleWorldRect({ x: Number.NaN, y: 0 }, 1, { width: 800, height: 600 })).toBeNull();
  });

  it("counts touching edges as intersecting and rejects disjoint rects", () => {
    const view = { x: 0, y: 0, width: 100, height: 100 };
    expect(rectsIntersect({ x: 100, y: 0, width: 10, height: 10 }, view)).toBe(true);
    expect(rectsIntersect({ x: 101, y: 0, width: 10, height: 10 }, view)).toBe(false);
    expect(rectsIntersect({ x: 0, y: -50, width: 10, height: 50 }, view)).toBe(true);
    expect(rectsIntersect({ x: 0, y: -51, width: 10, height: 50 }, view)).toBe(false);
  });

  it("treats non-finite geometry as intersecting (never culls garbage)", () => {
    const view = { x: 0, y: 0, width: 100, height: 100 };
    expect(rectsIntersect({ x: Number.NaN, y: 0, width: 10, height: 10 }, view)).toBe(true);
  });
});

/* ------------------------------------------------------------------ */
/* Node / wire visibility                                              */
/* ------------------------------------------------------------------ */

describe("node and wire viewport culling", () => {
  const viewport = visibleWorldRect({ x: 0, y: 0 }, 1, { width: 850, height: 600 }, 0)!;

  it("builds node rects from position + cached height + width 248", () => {
    expect(nodeWorldRect(makeNode("n", 600, 10), 180)).toEqual({
      x: 600,
      y: 10,
      width: 248,
      height: 180,
    });
  });

  it("keeps partially visible nodes and culls fully offscreen ones", () => {
    expect(isNodeInViewport(makeNode("a", 0, 0), 180, viewport)).toBe(true);
    expect(isNodeInViewport(makeNode("b", 700, 0), 180, viewport)).toBe(true); // 700..948 crosses 850
    expect(isNodeInViewport(makeNode("c", 900, 0), 180, viewport)).toBe(false);
    expect(isNodeInViewport(makeNode("d", 0, 700), 180, viewport)).toBe(false);
    expect(isNodeInViewport(makeNode("e", -248, 0), 180, viewport)).toBe(true); // right edge touches 0
    expect(isNodeInViewport(makeNode("f", -249, 0), 180, viewport)).toBe(false);
  });

  it("renders everything when the viewport is unknown or height is degenerate", () => {
    expect(isNodeInViewport(makeNode("far", 99999, 99999), 180, null)).toBe(true);
    expect(isNodeInViewport(makeNode("far", 99999, 99999), 0, viewport)).toBe(true);
    expect(isNodeInViewport(makeNode("far", Number.NaN, 0), 180, viewport)).toBe(true);
  });

  it("keeps a wire whose endpoints are offscreen but whose curve crosses the viewport", () => {
    expect(isWireInViewport({ x: -1000, y: 300 }, { x: 1000, y: 300 }, viewport)).toBe(true);
    expect(isWireInViewport({ x: -1000, y: 300 }, { x: -500, y: 300 }, viewport)).toBe(false);
    expect(isWireInViewport({ x: -1000, y: 300 }, { x: -500, y: 300 }, null)).toBe(true);
  });

  it("wire rect includes bezier control-point overshoot (dx = max(48, 0.45|dx|))", () => {
    // Anchors 10px apart: dx clamps to 48, control points at x=48 and
    // x=-38, so the conservative box is [-38, 48] — a viewport starting
    // at x=40 (past both anchors) must still see this wire.
    expect(wireWorldRect({ x: 0, y: 0 }, { x: 10, y: 0 })).toEqual({
      x: -38,
      y: 0,
      width: 86,
      height: 0,
    });
    const sliver = { x: 40, y: -10, width: 100, height: 20 };
    expect(isWireInViewport({ x: 0, y: 0 }, { x: 10, y: 0 }, sliver)).toBe(true);
    expect(isWireInViewport({ x: 0, y: 0 }, { x: 10, y: 0 }, { x: 49, y: -10, width: 10, height: 20 })).toBe(false);
  });

  it("filters a 20k-node chain to the visible few in one linear pass", () => {
    const N = 20000;
    const nodes: NodeInstance[] = Array.from({ length: N }, (_, i) =>
      makeNode(`n${i}`, i * 300, 0),
    );
    const wires: Wire[] = Array.from({ length: N - 1 }, (_, i) =>
      makeWire(`w${i}`, `n${i}`, `n${i + 1}`),
    );

    const start = performance.now();
    let visibleNodes = 0;
    for (const node of nodes) {
      if (isNodeInViewport(node, 180, viewport)) visibleNodes += 1;
    }
    let visibleWires = 0;
    for (let i = 0; i < wires.length; i++) {
      const a = { x: nodes[i]!.position[0]!, y: 95 };
      const b = { x: nodes[i + 1]!.position[0]!, y: 95 };
      if (isWireInViewport(a, b, viewport)) visibleWires += 1;
    }
    const elapsedMs = performance.now() - start;

    // Nodes at x=0/300/600 intersect [0,850]; wires 0,1,2 cross or touch it.
    expect(visibleNodes).toBe(3);
    expect(visibleWires).toBe(3);
    expect(elapsedMs).toBeLessThan(1000);
  });
});

/* ------------------------------------------------------------------ */
/* buildConnectedPinIndex + buildPinAnchorCache                        */
/* ------------------------------------------------------------------ */

describe("connected pin index and anchor cache", () => {
  it("indexes input and output pins per node in one pass", () => {
    const wires = [
      makeWire("w1", "a", "b"),
      makeWire("w2", "a", "c"),
      makeWire("w3", "b", "c"),
      makeWire("w4", "a", "b"), // duplicate collapses in the Set
    ];
    const index = buildConnectedPinIndex(wires);
    expect([...(index.inputsByNodeId.get("b") ?? [])]).toEqual(["in"]);
    expect([...(index.inputsByNodeId.get("c") ?? [])].sort()).toEqual(["in"]);
    expect([...(index.outputsByNodeId.get("a") ?? [])]).toEqual(["out"]);
    expect(index.inputsByNodeId.has("a")).toBe(false);
    expect(buildConnectedPinIndex([]).inputsByNodeId.size).toBe(0);
  });

  const spec: NodeSpec = {
    kind: "test.node",
    title: "Test Node",
    category: "Math",
    is_pure: true,
    description: "",
    inputs: [
      { id: "a", name: "A", pin_type: "Float", direction: "Input" },
      { id: "b", name: "B", pin_type: "Vec3", direction: "Input" },
      { id: "c", name: "C", pin_type: "Float", direction: "Input" },
    ],
    outputs: [
      { id: "out1", name: "Out1", pin_type: "Float", direction: "Output" },
      { id: "out2", name: "Out2", pin_type: "Bool", direction: "Output" },
    ],
  };
  const node: NodeInstance = {
    id: "n1",
    kind: "test.node",
    position: [100, 200],
    params: {},
    label: null,
  };
  const specByKind = new Map([[spec.kind, spec]]);

  it("precomputes input anchors with connected (23px) vs unconnected (55px Float / 101px Vec3) row heights", () => {
    // Base input anchor y = 200 + 36 (header) + 38 (strip) + 10 (pad) + 11 = 295.
    const unconnected = buildPinAnchorCache([node], specByKind, new Map());
    expect(unconnected.inputs.get(anchorCacheKey("n1", "a"))).toEqual({ x: 111, y: 295 });
    expect(unconnected.inputs.get(anchorCacheKey("n1", "b"))).toEqual({ x: 111, y: 350 }); // +55
    expect(unconnected.inputs.get(anchorCacheKey("n1", "c"))).toEqual({ x: 111, y: 451 }); // +101

    const connectedA = new Map([["n1", new Set(["a"])]]);
    const withWire = buildPinAnchorCache([node], specByKind, connectedA);
    expect(withWire.inputs.get(anchorCacheKey("n1", "b"))).toEqual({ x: 111, y: 318 }); // +23
    expect(withWire.inputs.get(anchorCacheKey("n1", "c"))).toEqual({ x: 111, y: 419 });
  });

  it("distinguishes node/pin ids whose space-concatenation would collide", () => {
    expect(anchorCacheKey("a b", "c")).not.toBe(anchorCacheKey("a", "b c"));
  });

  it("precomputes output anchors at the right edge, 23px per row", () => {
    const cache = buildPinAnchorCache([node], specByKind, new Map());
    expect(cache.outputs.get(anchorCacheKey("n1", "out1"))).toEqual({ x: 337, y: 295 });
    expect(cache.outputs.get(anchorCacheKey("n1", "out2"))).toEqual({ x: 337, y: 318 });
    // Unknown pins are absent: callers fall back to the direct formula.
    expect(cache.inputs.has(anchorCacheKey("n1", "nope"))).toBe(false);
    expect(buildPinAnchorCache([makeNode("u", 0, 0)], specByKind, new Map()).inputs.size).toBe(0);
  });
});

/* ------------------------------------------------------------------ */
/* Fit transform preservation (geometry untouched by culling)          */
/* ------------------------------------------------------------------ */

describe("fit transform still frames the whole graph", () => {
  it("fits the actual bounds of a very tall graph without clipping at 10%", () => {
    const nodes = [makeNode("a", -120, -400), makeNode("b", 3020, 159456)];
    const heights = new Map([["a", 300], ["b", 300]]);
    const fit = computeFitTransform(nodes, 1516, 506, { padding: 20, heights });
    expect(fit.zoom).toBeGreaterThan(0);
    expect(fit.zoom).toBeLessThan(0.01);
    for (const n of nodes) {
      expect(n.position[0] * fit.zoom + fit.x).toBeGreaterThanOrEqual(20 - 1e-8);
      expect((n.position[0] + 248) * fit.zoom + fit.x).toBeLessThanOrEqual(1496 + 1e-8);
      expect(n.position[1] * fit.zoom + fit.y).toBeGreaterThanOrEqual(20 - 1e-8);
      expect((n.position[1] + 300) * fit.zoom + fit.y).toBeLessThanOrEqual(486 + 1e-8);
    }
    // When fitted below the old wheel floor, one wheel event must not jump
    // to 10%/22%; normal cursor anchoring is retained.
    const cursor = { x: 758, y: 253 }, pan = { x: fit.x, y: fit.y };
    const next = computeWheelZoom(pan, fit.zoom, cursor, -120, { minZoom: fit.zoom });
    expect(next.zoom).toBeCloseTo(fit.zoom * Math.exp(0.144), 12);
    expect((cursor.y - next.pan.y) / next.zoom).toBeCloseTo((cursor.y - pan.y) / fit.zoom, 8);
    expect(computeWheelZoom(pan, fit.zoom, cursor, 120, {minZoom: fit.zoom}).zoom).toBe(fit.zoom);
  });

  it("computeFitTransform is unchanged for a simple two-node graph", () => {
    const fit = computeFitTransform(
      [makeNode("a", 0, 0), makeNode("b", 500, 0)],
      1000,
      800,
      { padding: 40 },
    );
    // Width 500+248=748, height estimate 176 (36+38+20+2*41): zoom clamps
    // to maxZoom 1.05 and the bbox is centered with 40px padding.
    expect(fit.zoom).toBeCloseTo(1.05, 9);
    expect(fit.x).toBeCloseTo(40 + (920 - 748 * 1.05) / 2, 6);
    expect(fit.y).toBeCloseTo(40 + (720 - 176 * 1.05) / 2, 6);
    expect(fit.panX).toBe(fit.x);
    expect(fit.panY).toBe(fit.y);
  });
});

/* ------------------------------------------------------------------ */
/* Canvas wiring (source-level: coalescing, caches, culling, flush)    */
/* ------------------------------------------------------------------ */

describe("BlueprintCanvas wheel/culling wiring", () => {
  const source = rawCanvasSource as string;

  it("coalesces wheel events into one React commit per animation frame", () => {
    const wheelBody = segment(source, "const onWheel", "addEventListener");
    expect(wheelBody).toContain("computeWheelZoom");
    expect(wheelBody).toContain("setViewportLive");
    expect(wheelBody).toMatch(/if \(next\.zoom === zoomRef\.current\) return;[\s\S]*setViewportLive/);
    // No per-event React state writes in the handler itself.
    expect(wheelBody).not.toContain("setZoom(");
    expect(wheelBody).not.toContain("setPan(");
    expect(source).toContain("scheduleViewportCommit");
    expect(source).toContain("requestAnimationFrame");
    expect(source).toContain("applyViewportToDom");
    expect(source).toContain('world.style.transform');
  });

  it("flushes the pending viewport before programmatic pin hit tests", () => {
    const pinHit = segment(source, "const pinFromPoint", "const onMove");
    expect(pinHit).toContain("flushPendingViewport()");
    expect(pinHit).toContain("elementFromPoint");
    expect(source).toContain("flushSync");
  });

  it("removes the per-pin wire rescans from the render path", () => {
    expect(source).not.toContain("isConnectedInput(graph");
    expect(source).not.toContain("isConnectedOutput(graph");
    expect(source).toContain("buildConnectedPinIndex");
    expect(source).toContain("pinConnected(connectedInputsByNodeId");
    expect(source).toContain("pinConnected(connectedOutputsByNodeId");
    expect(source).toContain("nodeHeightById");
  });

  it("renders wires from the anchor cache with O(1) pin lookups and culls offscreen wires", () => {
    const wireBody = segment(source, "{wireCandidates.map", "{wireDrag &&");
    expect(wireBody).toContain("getOutputAnchor(fromNode");
    expect(wireBody).toContain("getInputAnchor(toNode");
    expect(wireBody).toContain("isWireInViewport(a, b, viewportRect)");
    expect(wireBody).toContain("pinLookupByKind.get(fromNode.kind)?.outputs.get");
    expect(wireBody).toContain("pinLookupByKind.get(toNode.kind)?.inputs.get");
    expect(wireBody).not.toContain(".outputs.find");
    expect(wireBody).not.toContain(".inputs.find");
    expect(wireBody).not.toContain("outputAnchor(");
    expect(wireBody).not.toContain("inputAnchor(");
  });

  it("culls offscreen nodes/comment groups but force-keeps selection and drag participants", () => {
    expect(source).toContain("visibleWorldRect(pan, zoom, containerSize, VIEWPORT_OVERSCAN_PX)");
    expect(source).toContain("visibleNodes.map((node)");
    expect(source).toContain("nodeCandidates.filter(node=>forcedVisibleNodeIds.has(node.id)");
    expect(source).toContain("viewportIndexes?.nodes.candidates(viewportRect,forcedVisibleNodeIds)");
    expect(source).toContain("viewportIndexes?.wires.candidates(viewportRect,hoverWire?");
    expect(source).toContain("!drawGraph||editingLive||");
    expect(source).toContain("forcedVisibleNodeIds");
    expect(source).toContain("isNodeInViewport(");
    expect(source).toContain("rectsIntersect(");
    expect(source).toContain("ResizeObserver");
    const cullBlock = segment(source, "const forcedVisibleNodeIds", "const getInputAnchor");
    expect(cullBlock).toContain("hoverPin");
    expect(cullBlock).toContain("wireDrag");
    expect(cullBlock).toContain("hoverWire");
    expect(cullBlock).toContain('activeDrag?.kind === "node"');
  });

  it("keeps pan/zoom refs from being rewound by render-time assignment", () => {
    expect(source).not.toContain("panRef.current = pan;");
    expect(source).not.toContain("zoomRef.current = zoom;");
    expect(source).toContain("commitViewport(panRef.current");
  });
});
