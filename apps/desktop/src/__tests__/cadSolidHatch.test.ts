import { expect, it } from "vitest";
import { cadDocumentToScene, parseDxfText } from "../cad/tomoCad";

const rectangle = (x: number, y: number, w: number, h: number) =>
  [[x, y], [x + w, y], [x + w, y + h], [x, y + h]];
const hole = rectangle(2, 1, 2, 1);

function hatch(inner: number[][] | null = hole, lines = false, ...more: number[][][]) {
  const rings = [rectangle(0, 0, 6, 4), ...(inner ? [inner] : []), ...more];
  return [
    0, "HATCH", 100, "AcDbEntity", 8, "PLAN", 100, "AcDbHatch", 10, 0, 20, 0, 30, 2,
    210, 0, 220, 0, 230, 1, 2, "SOLID", 70, 1, 71, 0, 91, rings.length,
    ...rings.flatMap((ring, i) =>
      lines
        ? [
            92, i ? 0 : 1, 93, ring.length,
            ...ring.flatMap(([x, y], j) => {
              const [u, v] = ring[(j + 1) % ring.length];
              return [72, 1, 10, x, 20, y, 11, u, 21, v];
            }),
            97, 0,
          ]
        : [92, i ? 2 : 3, 72, 0, 73, 1, 93, ring.length, ...ring.flatMap(([x, y]) => [10, x, 20, y]), 97, 0]),
    75, 0, 76, 1, 98, 1, 10, 1, 20, 1, "",
  ].join("\n");
}

function drawing(record: string, block = false) {
  const section = block ? "0\nSECTION\n2\nBLOCKS\n0\nBLOCK\n2\nA\n" + record + "0\nENDBLK\n0\nENDSEC\n" : "";
  return parseDxfText(
    "0\nSECTION\n2\nHEADER\n9\n$INSUNITS\n70\n6\n0\nENDSEC\n" +
      section +
      "0\nSECTION\n2\nENTITIES\n" +
      (block ? "0\nINSERT\n2\nA\n" : record) +
      "0\nLINE\n8\nAXIS\n10\n0\n20\n0\n11\n6\n21\n0\n0\nENDSEC\n0\nEOF\n",
  );
}

it.each([
  { lines: true, more: [] },
  { lines: false, more: [] },
  { lines: true, more: [rectangle(0.5, 1, 1, 1)] },
  { lines: false, more: [rectangle(4, 2.5, 1, 1).reverse()] },
])("preserves every boundary without covering any hole: %j", ({ lines, more }) => {
  const doc = drawing(hatch(hole, lines, ...more));
  const scene = cadDocumentToScene(doc);
  expect(scene.meshes).toHaveLength(1);
  const [mesh] = scene.meshes;
  expect(mesh.layer).toBe("PLAN");
  expect(mesh.edges).toHaveLength(more.length ? 24 : 16);
  expect(mesh.indices).toHaveLength(more.length ? 42 : 24);
  expect(mesh.positions.every((p) => p[2] === 2)).toBe(true);
});

it("keeps one ring as a flat surface, applies drawing units and offsets once", () => {
  const mesh = cadDocumentToScene(drawing(hatch(null)), { unitScaleOverride: 0.001, centerToOrigin: true }).meshes[0];
  expect(mesh.indices).toHaveLength(6);
  expect(mesh.positions.every(([x, y, z]) => Math.abs(x) === 0.003 && Math.abs(y) === 0.002 && z === 0.002)).toBe(true);
});

it("imports associative, pattern, outermost-style, inside-block, and 3-hole hatches cleanly", () => {
  for (const doc of [
    drawing(hatch().replace("75\n0", "75\n1")),
    drawing(hatch().replace("SOLID", "ANSI31")),
    drawing(hatch().replace("71\n0", "71\n1")),
    drawing(hatch(), true),
    drawing(hatch(hole, false, rectangle(0.5, 1, 1, 1), rectangle(4, 2.5, 1, 1))),
  ]) {
    const scene = cadDocumentToScene(doc);
    expect(scene.meshes.length).toBeGreaterThanOrEqual(1);
  }
});

it("supports non-+Z OCS normals while rejecting genuinely zero-normal hatches", () => {
  const sloped = drawing(hatch().replace("210\n0\n220\n0\n230\n1", "210\n0\n220\n0.6\n230\n0.8"));
  expect(cadDocumentToScene(sloped).meshes).toHaveLength(1);

  const zeroNormal = drawing(hatch().replace("210\n0\n220\n0\n230\n1", "210\n0\n220\n0\n230\n0"));
  expect(zeroNormal.warnings).toContain("Skipped 1 unsupported or invalid HATCH records.");
  expect(cadDocumentToScene(zeroNormal).meshes).toEqual([]);
});
