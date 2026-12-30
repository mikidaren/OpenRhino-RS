import * as T from "three";

// World-projected finishes, luminous patches and sorted glass need world vertices.
// Imported UVs and cutouts are local, so all occurrences can use one stream.
export function families(meshes: T.Mesh[], partition?: (mesh: T.Mesh) => number) {
  const shared = new Map<string, T.Mesh[]>();
  const groups = new Map<T.Mesh, T.Mesh[]>();
  const ordinary: T.Mesh[] = [];
  for (const mesh of meshes) {
    const m = mesh.material as T.MeshStandardMaterial;
    if (!mesh.userData.tomoAsset || Array.isArray(m) || m.opacity < 0.999 || m.userData.tile ||
        m.emissive?.getHex() || mesh.matrixWorld.determinant() <= 0) {
      ordinary.push(mesh);
      continue;
    }
    const key = [mesh.geometry.uuid, m.uuid, mesh.userData.motionProxy, partition?.(mesh)].join("/");
    const list = shared.get(key) ?? [];
    list.push(mesh);
    shared.set(key, list);
  }
  for (const list of shared.values()) {
    if (list.length === 1 && !list[0].userData.motionProxy) ordinary.push(list[0]);
    else groups.set(list[0], list);
  }
  return { ordinary, groups };
}
