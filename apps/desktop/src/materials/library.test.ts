import { expect, it } from "vitest";
import { catalog, filter, members, toggleMember, type Group } from "./library";
import { textures } from "./textures";
import { nativeFinish, projectFinish } from "../app/nativeMaterials";
import { nativeDocumentDisplayV2 } from "../viewport/nativeDocumentDisplayV2";
import * as T from "three";
it("selects bilingual presets, including CC0 textures, independently of locale", () => {
  const all = catalog(true);
  expect(filter(all, "oak veneer")[0].brush.name).toBe("橡木饰面");
  expect(filter(catalog(false), "橡木")[0].brush.textureId).toBe(filter(all, "oak")[0].brush.textureId);
  expect(new Set(textures.map((t) => t.id)).size).toBe(12);
  expect(textures.every((t) => t.slot < 12 && t.metres > 0)).toBe(true);
});
it("shares membership without duplicating or deleting the source finish", () => {
  const item = catalog(true)[0];
  const group: Group = { id: "wood", name: "Wall", items: [] };
  const first = toggleMember(group, item),
    second = toggleMember({ ...group, id: "floor" }, item);
  expect(toggleMember(first, item).items).toHaveLength(0);
  expect(members(second, catalog(false))[0].brush.name).toBe("Plywood");
  expect(group.items).toHaveLength(0);
});
it("retains physical properties and texture identity through native paint and sampling", () => {
  for (const item of catalog(false).filter((i) => i.brush.textureId)) {
    const m = nativeFinish(item.brush);
    const picked = projectFinish({ ...m, name: "Custom" });
    expect(picked.textureId).toBe(item.key);
    expect(picked.appearance!.roughness).toBeCloseTo(item.brush.appearance!.roughness);
    expect(nativeFinish(picked).render_material_id).toBe(item.key);
  }
});
it("binds the texture to native display materials by UUID even after renaming", () => {
  const finish = nativeFinish(catalog(true)[0].brush);
  const host = nativeDocumentDisplayV2(
    { objects: [], layers: [], instances: [], definitions: [], materials: [finish], definitionViews: [] },
    new T.MeshStandardMaterial(),
    new T.LineBasicMaterial(),
  );
  const mat = host.material(
    { hidden: false, locked: false, color: finish.diffuse, transparency: 0, finish: { ...finish } },
    true,
  );
  expect(mat.userData.tile.asset).toBe("plywood");
  host.dispose();
});
