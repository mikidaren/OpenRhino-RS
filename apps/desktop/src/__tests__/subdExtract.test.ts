import { describe, expect, it } from "vitest";
import { createSubDBoxCage, subdCageToMesh, SubDDisplayToggle } from "../core/geometry/subd";
import { extractSubDControlPolygon, extractSubDRenderMesh } from "../core/geometry/subdExtract";

describe("SubD mesh extraction", () => {
  it("extracts original shared vertices with only polygon boundary edges", () => {
    const cage = createSubDBoxCage();
    const original = JSON.stringify(cage);
    const mesh = extractSubDControlPolygon(cage, "control", { layer: "Output" });
    expect(mesh.positions).toEqual(cage.vertices);
    expect(mesh.indices).toHaveLength(36);
    expect(new Set(mesh.indices).size).toBe(8);
    expect(mesh.edges).toHaveLength(24);
    for (let i = 0; i < mesh.edges.length; i += 2) {
      const a = mesh.edges[i], b = mesh.edges[i + 1];
      expect(a.filter((n, axis) => n !== b[axis])).toHaveLength(1);
    }
    expect(mesh.layer).toBe("Output");
    expect(mesh.id).toBe("control");
    mesh.positions[0][0] += 10;
    mesh.edges[0][0] += 10;
    expect(JSON.stringify(cage)).toBe(original);
  });

  it("extracts exactly the generated smooth preview even in box display", () => {
    const cage = createSubDBoxCage();
    const expected = subdCageToMesh(cage, "preview");
    const box = SubDDisplayToggle(cage, "box");
    expect(box.smooth).toBe(false);
    expect(box.vertices).toEqual(cage.vertices);
    expect(box.faces).toEqual(cage.faces);
    const mesh = extractSubDRenderMesh(box, "result");
    expect(mesh.positions).toEqual(expected.positions);
    expect(mesh.normals).toEqual(expected.normals);
    expect(mesh.indices).toEqual(expected.indices);
    expect(mesh.positions.length).toBeGreaterThan(cage.vertices.length);
    expect(mesh.color).toEqual(cage.color);
    expect(mesh.layer).toBe(cage.layer);
    expect(mesh.id).toBe("result");
    expect(box.smooth).toBe(false);
  });
});
