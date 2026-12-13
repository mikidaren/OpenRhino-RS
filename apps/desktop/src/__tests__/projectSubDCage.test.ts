import { describe, expect, it } from "vitest";
import { buildOpenRhinoProject, deserializeOpenRhinoProject, serializeOpenRhinoProject } from "../core/projectIO";
import { cloneSubDCage, subdCageToMesh, type SubDCage } from "../core/geometry/subd";

const shape: SubDCage = {
  vertices: [[0, 0, 0], [4, 0, 0], [0, 3, 2], [4, 3, 2], [0, 8, 0], [4, 8, 0]],
  faces: [[0, 1, 3, 2], [2, 3, 5, 4]], creases: [[2, 3]],
  smooth: true, level: 2, name: "SubD roof loft", layer: "Roof", color: [233, 236, 236],
};

describe("native project SubD cage persistence", () => {
  it("reopens a live editable cage beside its baked mesh and regenerates edited geometry", () => {
    const mesh = subdCageToMesh(shape, "loft-roof");
    const saved = serializeOpenRhinoProject({ meshes: [mesh], subdCages: [{ meshId: mesh.id, cage: shape }] });
    const loaded = deserializeOpenRhinoProject(saved);
    if (!loaded.ok) throw new Error(loaded.error);
    expect(loaded.project.meshes).toEqual([mesh]);
    expect(loaded.project.subdCages).toEqual([{ meshId: mesh.id, cage: shape }]);
    const recovered = cloneSubDCage(loaded.project.subdCages![0]!.cage);
    recovered.vertices[2] = [0, 3, 4];
    const changedMesh = subdCageToMesh(recovered, mesh.id);
    expect(changedMesh.positions).not.toEqual(mesh.positions);
    expect(changedMesh.indices).toEqual(mesh.indices);
    expect(shape.vertices[2]).toEqual([0, 3, 2]);
  });

  it("rejects invalid topology and stale IDs without dropping the persisted mesh", () => {
    const mesh = subdCageToMesh(shape, "loft-roof");
    const project = buildOpenRhinoProject({
      meshes: [mesh],
      subdCages: [
        { meshId: "missing", cage: shape },
        { meshId: mesh.id, cage: { ...shape, faces: [[0, 1, 99]] } },
        { meshId: mesh.id, cage: { ...shape, creases: [[2, 2]] } },
      ],
    });
    expect(project.subdCages).toEqual([]);
    expect(project.meshes).toEqual([mesh]);
    expect(buildOpenRhinoProject({ meshes: [mesh] }).subdCages).toBeUndefined();
  });

  it("restores only one cage per scene ID and uses existing scene metadata for later edits", () => {
    const mesh = { ...subdCageToMesh(shape, "loft-roof"), name: "Moved roof", layer: "Parts" };
    const project = buildOpenRhinoProject({
      meshes: [mesh],
      subdCages: [{ meshId: mesh.id, cage: shape }, { meshId: mesh.id, cage: shape }],
    });
    expect(project.subdCages).toEqual([{
      meshId: mesh.id, cage: { ...shape, name: "Moved roof", layer: "Parts" },
    }]);
  });
});
