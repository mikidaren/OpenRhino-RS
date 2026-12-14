import { expect, it } from "vitest";
import { EMPTY_GRAPH } from "../app/constants";
import { deferBlankBlueprint } from "../app/deferBlankBlueprint";

it("defers only the Web 3D startup timer, never visible canvas or native evaluation", () => {
  expect(deferBlankBlueprint(EMPTY_GRAPH, "viewport", false)).toBe(true);
  expect(deferBlankBlueprint(EMPTY_GRAPH, "viewport", true)).toBe(false);
  expect(deferBlankBlueprint(EMPTY_GRAPH, "split", false)).toBe(false);
  expect(deferBlankBlueprint(EMPTY_GRAPH, "blueprint", false)).toBe(false);
});

it("does not classify a restored document as the initial canvas by shape", () => {
  expect(deferBlankBlueprint({ ...EMPTY_GRAPH }, "viewport", false)).toBe(false);
  expect(deferBlankBlueprint({ ...EMPTY_GRAPH, nodes: [] }, "viewport", false)).toBe(false);
  const box = { ...EMPTY_GRAPH.nodes[0], kind: "solid.box" };
  expect(deferBlankBlueprint({ ...EMPTY_GRAPH, nodes: [box] }, "viewport", false)).toBe(false);
});
