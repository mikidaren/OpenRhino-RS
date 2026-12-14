import { expect, it } from "vitest";
import { EMPTY_GRAPH } from "../app/constants";
import { deferBlankBlueprint } from "../app/deferBlankBlueprint";

it("defers the untouched Web starter in any layout but keeps native startup", () => {
  expect(deferBlankBlueprint(EMPTY_GRAPH, false)).toBe(true);
  expect(deferBlankBlueprint(EMPTY_GRAPH, true)).toBe(false);
});

it("does not classify a restored document as the initial canvas by shape", () => {
  expect(deferBlankBlueprint({ ...EMPTY_GRAPH }, false)).toBe(false);
  expect(deferBlankBlueprint({ ...EMPTY_GRAPH, nodes: [] }, false)).toBe(false);
  const box = { ...EMPTY_GRAPH.nodes[0], kind: "solid.box" };
  expect(deferBlankBlueprint({ ...EMPTY_GRAPH, nodes: [box] }, false)).toBe(false);
});
