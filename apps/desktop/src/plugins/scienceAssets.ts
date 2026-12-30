import { finishAtlas } from "../materials/mapping";
import { finishBytes, tileStride } from "../materials/placement";
import { Surfaces } from "../render/scene";
import { fullMeshes, visible, type Context } from "../tomoAsset/workspace";
import { codes, type ScienceJob, type ScienceQuery, type packTriangles } from "./science";
import type { SceneSource } from "./scene";

/** Append only definition triangles. The renderer owns all asset transforms, UVs and cutoffs. */
export async function appendAssets(
  ordinary: ReturnType<typeof packTriangles>,
  source: SceneSource,
  layers: NonNullable<ScienceQuery["assetLayers"]>,
) {
  const ctx: Context = {
    w: source.assets!, layer: "",
    unit: { mm: 0.001, cm: 0.01, m: 1, in: 0.0254, ft: 0.3048 }[source.displayUnits],
    hidden: new Set(source.layers.filter(l => l.layerHidden).map(l => l.name)),
  };
  const instances = visible(ctx);
  const classes = new Map<string, number>();
  for (const item of instances) {
    if (!ctx.w.models.has(item.id)) throw new Error("Asset not loaded: " + item.id);
    classes.set(item.key, item.layer === layers.vegetation ? codes.vegetation
      : item.layer === layers.ground ? codes.ground : codes.building);
  }
  const surfaces = new Surfaces();
  try {
    const furniture = fullMeshes(ctx);
    const packed = surfaces.build({ furniture }, mesh => classes.get(mesh.userData.tomoAsset)!);
    const { data, placements, tiles, masked, assetMaps } = packed;
    const prefix = ordinary.labels.length;
    const sourceFaces = data.length / 36;
    let placedFaces = sourceFaces;
    for (let i = 0; i < placements.length;) {
      // Run starts are vertex offsets, counts are shared across all matrices.
      placements[i] += prefix * 3;
      const copies = placements[i + 2];
      placedFaces += (copies - 1) * placements[i + 1] / 3;
      i += 4 + copies * 16;
    }
    const vertices = new Float32Array(ordinary.vertices.length + data.length);
    vertices.set(ordinary.vertices);
    vertices.set(data, ordinary.vertices.length);
    const labels = new Uint8Array(prefix + sourceFaces);
    labels.set(ordinary.labels);
    labels.set(surfaces.labels, prefix);
    const owners = new Uint32Array(labels.length);
    owners.set(ordinary.owners);
    owners.fill(0xffffffff, prefix);
    let mask: ScienceJob["mask"];
    if (masked) {
      const aligned = new Float32Array(labels.length * tileStride);
      aligned.set(tiles, prefix * tileStride);
      const needsAtlas = tiles.some((v,i) => i % tileStride === 0 && v > 0 && tiles[i+9] > 0);
      const finishes = needsAtlas ? await finishAtlas() : new Uint8Array();
      // The worker takes ownership. Never detach renderer caches.
      const maps = new Uint8Array(finishes.length + assetMaps.length);
      maps.set(finishes);
      maps.set(assetMaps, finishes.length);
      mask = { tiles: aligned, maps, assetBase: finishes.length / finishBytes };
    }
    return { vertices, labels, owners, placements, mask,
      assets: { instances: instances.length, sourceFaces, placedFaces, masked } };
  } finally {
    surfaces.dispose();
  }
}
