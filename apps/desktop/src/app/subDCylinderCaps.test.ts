import { expect, it } from "vitest";
import { createSubDCylinderCage, subdCageToMesh } from "../core/geometry/subd";
import { deserializeOpenRhinoProject, serializeOpenRhinoProjectStrict } from "../core/projectIO";
import { hasClosedSubDCage } from "./subDClosure";

for (const smooth of [false, true]) {
  it(`pairs caps, preserving old and new cylinder snapshots (smooth=${smooth})`, () => {
    for (const n of [3, 12, 32]) {
      const cage = createSubDCylinderCage(3, 6, n, [7, -4, 2]);
      cage.smooth = smooth;
      const lower = cage.faces[2*n]!;
      const upper = cage.faces[2*n+1]!;
      expect(lower[0]).toBe(0);
      for (let i = 0; i < n; i++) {
        const j = (i+1)%n;
        expect([lower[i], lower[j]]).toEqual([(n-i)%n, (n-j)%n]);
        expect([upper[i], upper[j]]).toEqual([2*n+i, 2*n+j]);
      }
      expect(hasClosedSubDCage(cage)).toBe(true);
      const old = structuredClone(cage);
      old.faces[2*n] = Array.from({length:n}, (_, i) => i);
      expect(hasClosedSubDCage(old)).toBe(false);
      for (const source of [old, cage]) {
        const mesh = { ...subdCageToMesh(source, "sample"), opacity:0.8, roughness:0.4, metalness:0.25 };
        const state = { meshes:[mesh], subdCages:[{meshId:mesh.id, cage:source}] };
        const read = deserializeOpenRhinoProject(serializeOpenRhinoProjectStrict(state));
        if (!read.ok) throw Error(read.error);
        // JSON normalizes signed zero in flat normals.
        expect(read.project.meshes).toEqual(JSON.parse(JSON.stringify(state.meshes)));
        expect(read.project.subdCages).toEqual(state.subdCages);
      }
    }
  });
}
