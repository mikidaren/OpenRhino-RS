import { expect, it } from "vitest";
import { Vector2, Group, ShapeUtils } from "three";
import {
  caps,
  loops,
  mountCaps,
  panels,
  triangulate,
  type Panel,
} from "./sectionCap";
import { drawing } from "./sectionExport";
import type { Item } from "./index";
import { renderToStaticMarkup } from "react-dom/server";
import { SectionsPanel } from "./SectionsPanel";
const square = (s: number) =>
  [
    [-s, -s],
    [s, -s],
    [s, s],
    [-s, s],
  ].map(([x, y]) => new Vector2(x, y));
const edges = (s: number) => square(s).map((v, i, a) => [v, a[(i + 1) % 4]]);
it("leaves shafts open and disposes of both buffers", () => {
  const rings = loops([...edges(1), ...edges(2).reverse()]);
  const faces = triangulate(rings);
  expect(faces.reduce((sum, f) => sum + Math.abs(ShapeUtils.area(f)), 0)).toBe(
    12,
  );
  expect(loops(edges(1).slice(1))).toEqual([]);
  const group = new Group(),
    data = caps(
      [{ rings, faces } as Panel],
      { axis: "x", position: 3, enabled: true, flip: true },
      false,
    );
  expect(data[0].positions.every((p) => p[0] === 3)).toBe(true);
  const stop = mountCaps(group, data);
  expect(group.children.length).toBe(2);
  stop();
  expect(group.children).toEqual([]);
});
it("cuts all axes in world coordinates, ignoring hidden objects", () => {
  const positions = Array.from({ length: 8 }, (_, i) => [
    i & 1,
    (i >> 1) & 1,
    i >> 2,
  ]);
  const cache = {
    placement: {
      origin: { x: 0, y: 0, z: 0 },
      x_axis: { x: 1, y: 0, z: 0 },
      y_axis: { x: 0, y: 1, z: 0 },
      normal: { x: 0, y: 0, z: 1 },
    },
    positions,
    normals: positions,
    triangleFaceIds: [],
    indices: [
      0, 1, 3, 0, 3, 2, 4, 5, 7, 4, 7, 6, 0, 4, 5, 0, 5, 1, 2, 6, 7, 2, 7, 3, 0,
      2, 6, 0, 6, 4, 1, 3, 7, 1, 7, 5,
    ],
    edges: [],
  };
  const item = { cache, category: "Wall", objectId: "id" } as unknown as Item;
  for (const axis of ["x", "y", "z"] as const) {
    const plane = { enabled: true, position: 0.55, axis, flip: true };
    expect(panels([item], plane, new Set(["id"]))).toHaveLength(0);
    const parts = panels([item], plane, new Set());
    expect(Math.abs(ShapeUtils.area(parts[0].rings[0]))).toBeCloseTo(1);
    const svg = drawing(parts, "A&B", "svg", false);
    expect(svg).toContain('id="WALL"><path');
    expect(svg).toContain("A&amp;B");
    const dxf = drawing(parts, "Floor", "dxf", false).split("\r\n");
    expect(dxf).toContain("SOLID");
    expect(dxf).toContain("LWPOLYLINE");
    expect(dxf[dxf.indexOf("$INSUNITS") + 2]).toBe("4");
  }
});
it("hides edges behind a cap and exposes both export controls", () => {
  const r = square(1);
  const svg = drawing(
    [
      {
        rings: [r],
        faces: triangulate([r]),
        category: "Wall",
        edges: [
          [
            [0, 0, -1],
            [0.5, 0, -1],
          ],
        ],
        triangles: [],
      },
    ],
    "A",
    "svg",
    true,
  );
  expect(svg).not.toContain('fill="none"');
  expect(
    renderToStaticMarkup(
      <SectionsPanel
        tool={{ enabled: true, filled: true } as never}
        zh={false}
        show={false}
        levels={[]}
        lint={false}
        openLint={() => {}}
        switchTab={() => {}}
      />,
    ),
  ).toMatch(/SVG.*DXF/);
});
