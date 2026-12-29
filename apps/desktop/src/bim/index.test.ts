import { expect, it } from "vitest";
import { buildIndex, categories } from "./index";
import { readLabels } from "./ifc";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";

const guid = (n: number) => String(n).padStart(22, "0");
function fixture(types: string[]) {
  const rows = types.map(
    (type, i) =>
      "#" +
      (100 + i) +
      "=IFC" +
      type +
      "('" +
      guid(i) +
      "',$,'A;B,C''D',$,$,#1,#2,'T',.NOTDEFINED.);",
  );
  return (
    rows.join("\n") +
    String.raw`
  #1=IFCBUILDINGSTOREY('a',$,'L1',$,$,#7,$,$,.ELEMENT.,$);
  #2=IFCBUILDINGSTOREY('b',$,'\X2\57304E0B\X0\',$,$,#7,$,$,.ELEMENT.,-3000.);
  #3=IFCSIUNIT(*,.LENGTHUNIT.,.MILLI.,.METRE.);
  #4=IFCRELCONTAINEDINSPATIALSTRUCTURE('c',$,$,$,(#100),#1);
  #5=IFCRELCONTAINEDINSPATIALSTRUCTURE('d',$,$,$,(#101,#102),#2);
  #6=IFCCARTESIANPOINT((0.,0.,250.));
  #7=IFCLOCALPLACEMENT($,#8);
  #8=IFCAXIS2PLACEMENT3D(#6,$,$);`
  );
}
const view = (n: number) =>
  ({
    documentId: "d",
    revision: 1,
    undoDepth: 0,
    redoDepth: 0,
    caches: [],
    unavailable: Array.from({ length: n }, (_, i) => ({
      kind: "body" as const,
      entityId: "ifc4:" + guid(i),
      code: "noMesh",
    })),
  }) satisfies KernelReadProjectionV2;
it("joins by GlobalId, retains missing geometry, handles basement, placement and unknown", () => {
  const types = [
    "BEAM",
    "SLAB",
    "COLUMN",
    "WALL",
    "DOOR",
    "CURTAINWALL",
    "STAIRFLIGHT",
    "RAILING",
    "OPENINGELEMENT",
    "X",
    "ROOF",
    "FOOTING",
    "WINDOW",
    "STAIR",
  ];
  const index = buildIndex(view(types.length), readLabels(fixture(types)));
  expect(
    index.levels.map((l) => [l.name, l.elevation, l.items.length]),
  ).toEqual([
    ["地下", -3, 2],
    ["L1", 0.25, 1],
    ["Unassigned", undefined, 11],
  ]);
  expect(categories.map((c) => index.counts.get(c))).toEqual([
    1, 3, 1, 1, 1, 2, 2, 1, 1, 1,
  ]);
  expect(index.empty).toBe(14);
  expect(index.items.get("ifc4:" + guid(0))?.semantic?.tag).toBe("T");
});
it("keeps all 10000 distinct ids without mutating the projection", () => {
  const projection = Object.freeze(view(10000));
  const index = buildIndex(
    projection,
    readLabels(fixture(Array(10000).fill("WALL"))),
  );
  expect(index.counts.get("Wall")).toBe(10000);
  expect(index.items.size).toBe(10000);
  expect(index.levels[2].groups.get("Wall")).toHaveLength(9997);
});
