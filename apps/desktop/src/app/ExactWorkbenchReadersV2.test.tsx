import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it, vi } from "vitest";
import { DEFAULT_AIDS, EMPTY_GRAPH } from "./constants";
import {
  ExactRhinoStatusBar,
  collectExactSelectionV2,
  countExactObjectsV2,
  countStatusObjectsOutsideExactV2,
  countExactSelectionV2,
} from "./ExactWorkbenchReadersV2";
import type { createExactInteractionSelectionV2 } from "./exactInteractionSelectionV2";
import type { KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import { KineticTimeline } from "../components/KineticTimeline";

type ExactInteractionSelectionV2 = ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;

function makeView(bodyIds: string[], curveIds: string[] = []): KernelReadProjectionV2 {
  return {
    documentId: "doc-1",
    revision: 2,
    caches: bodyIds.map(bodyId => ({
      bodyId,
      placement: { origin: { x: 0, y: 0, z: 0 }, x_axis: { x: 1, y: 0, z: 0 }, y_axis: { x: 0, y: 1, z: 0 }, normal: { x: 0, y: 0, z: 1 } },
      positions: [],
      normals: [],
      indices: [],
      edges: [],
      triangleFaceIds: [],
      edgeSegmentIds: [],
    })),
    curveCaches: curveIds.map(entityId => ({
      entityId,
      representation: "line",
      placement: { origin: { x: 0, y: 0, z: 0 }, x_axis: { x: 1, y: 0, z: 0 }, y_axis: { x: 0, y: 1, z: 0 }, normal: { x: 0, y: 0, z: 1 } },
      positions: [[0, 0, 0], [1, 0, 0]],
    })),
    unavailable: [],
    undoDepth: 0,
    redoDepth: 0,
  };
}

function makeSource(snapshot: ExactInteractionSelectionV2) {
  return {
    get: () => snapshot,
    subscribe: () => () => {},
  };
}

describe("ExactWorkbenchReadersV2 counters and multi-select", () => {
  const view = makeView(["body_1", "body_2"], ["curve_1"]);

  it("excludes only exact Blueprint preview bodies from the committed CAD status count", () => {
    const legacy = [{id:"legacy"}, {id:"deleted"}], deleted = ["deleted"];
    // Two preview bodies are displayed; the committed native document is empty.
    expect(countStatusObjectsOutsideExactV2(true, [], 2, [], 0)).toBe(0);
    expect(countStatusObjectsOutsideExactV2(true, legacy, 3, deleted, 1)).toBe(2);
    // A non-exact Blueprint retains the existing visible render-object count.
    expect(countStatusObjectsOutsideExactV2(false, legacy, 3, deleted, 1)).toBe(4);
    // Native count is independent of the Blueprint evaluation and added once.
    expect(countStatusObjectsOutsideExactV2(true, [], 2, [], 0) + countExactObjectsV2(makeView(["a","b"]))).toBe(2);
  });

  it("counts exact objects and deduplicated selections across single and group picks", () => {
    expect(countExactObjectsV2(undefined)).toBe(0);
    expect(countExactObjectsV2(view)).toBe(3);

    const empty: ExactInteractionSelectionV2 = { view };
    expect(countExactSelectionV2(empty, view)).toBe(0);

    const single: ExactInteractionSelectionV2 = {
      view,
      body: { intent: "body", pick: { documentId: "doc-1", revision: 2, bodyId: "body_1", kind: "face", id: "f1" } },
    };
    expect(countExactSelectionV2(single, view)).toBe(1);

    const multi: ExactInteractionSelectionV2 = {
      view,
      group: {
        bodies: [
          { documentId: "doc-1", revision: 2, bodyId: "body_1", kind: "face", id: "f1" },
          { documentId: "doc-1", revision: 2, bodyId: "body_2", kind: "face", id: "f2" },
        ],
        curves: [
          { documentId: "doc-1", revision: 2, kind: "curve", entityId: "curve_1" },
        ],
      },
    };
    expect(collectExactSelectionV2(multi, view)).toEqual({
      bodyIds: ["body_1", "body_2"],
      curveIds: ["curve_1"],
      pointIds: [],
    });
    expect(countExactSelectionV2(multi, view)).toBe(3);

    // Stale view snapshot must not count.
    expect(countExactSelectionV2(multi, makeView(["body_1"]))).toBe(0);
  });

  it("renders ExactRhinoStatusBar with exact object and selection counts", () => {
    const multi: ExactInteractionSelectionV2 = {
      view,
      group: {
        bodies: [
          { documentId: "doc-1", revision: 2, bodyId: "body_1", kind: "face", id: "f1" },
          { documentId: "doc-1", revision: 2, bodyId: "body_2", kind: "face", id: "f2" },
        ],
        curves: [],
      },
    };
    const html = renderToStaticMarkup(
      <ExactRhinoStatusBar
        selectionSource={makeSource(multi)}
        readView={view}
        cursorPos={[0, 0, 0]}
        activeLayer="Default"
        aids={DEFAULT_AIDS}
        selectedCount={0}
        totalObjects={0}
        lastCommand={null}
        isTauri={false}
        onToggleAid={vi.fn()}
        onGumballModeChange={vi.fn()}
        onRunCommand={vi.fn()}
      />,
    );
    expect(html).toContain("2 selected");
    expect(html).toContain("/ 3 objects");
  });
});

describe("KineticTimeline hideCollapsedBar", () => {
  it("renders nothing when collapsed with hideCollapsedBar=true, and renders timeline when open", () => {
    const hidden = renderToStaticMarkup(
      <KineticTimeline graph={EMPTY_GRAPH} onUpdateSlider={vi.fn()} open={false} onToggleOpen={vi.fn()} language="zh-CN" hideCollapsedBar />,
    );
    expect(hidden).toBe("");

    const shown = renderToStaticMarkup(
      <KineticTimeline graph={EMPTY_GRAPH} onUpdateSlider={vi.fn()} open onToggleOpen={vi.fn()} language="zh-CN" hideCollapsedBar />,
    );
    expect(shown).toContain("动态建筑");
  });
});
