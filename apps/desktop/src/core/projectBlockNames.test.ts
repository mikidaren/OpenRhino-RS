import { expect, it } from "vitest";
import { deserializeTomo3DProject, serializeTomo3DProjectStrict } from "./projectIO";

const chair = { name: "Chair", basePoint: [0, 0, 0], meshes: [], curves: [] };
const shifted = { ...chair, basePoint: [10, 0, 0] };
const open = (blocks: typeof chair[]) => deserializeTomo3DProject(JSON.stringify({
  schemaVersion: 2, app: "TOMO3D", blocks,
  curves: [{ id: "leg", kind: "Line", closed: false, points: [[0, 0, 0], [0, 0, 1]] }],
  blockInstances: [{ id: "placed", blockName: "Chair", objectIds: ["leg"],
    insertion: [0, 0, 0], scale: 1, angleDeg: 0 }],
}));

it("rejects ambiguous block definitions on Open rather than failing the next Save", () => {
  expect(open([chair, shifted])).toMatchObject({
    ok: false, error: expect.stringContaining("blocks[1].name: duplicate definition Chair"),
  });
});

it("preserves distinct block definitions and their instance binding through Save", () => {
  const result = open([chair, { ...shifted, name: "Chair 2" }]);
  if (!result.ok) throw Error(result.error);
  const saved = JSON.parse(serializeTomo3DProjectStrict(result.project));
  expect(saved.blocks).toHaveLength(2);
  expect(saved.blockInstances[0].blockName).toBe("Chair");
});
