import { snapshotResponse } from "./detailSettings";
import type { Instance } from "../tomoAsset/archive";
import { textureId, type TextureSource } from "./localTexture";
import { textures } from "./textures";

// Native materials and furniture reference the finish UUID. The source UUID
// always names an image, never another finish. Lengths are metres, angles radians.
export type FinishRecord = {
  id: string;
  source: string;
  pbr?: { detail: string; masked: boolean; set: string };
  placement: {
    width: number;
    height: number;
    angle: number;
    origin: [number, number];
    flipU?: boolean;
    flipV?: boolean;
  };
};

export function indexFinishes(records: readonly FinishRecord[], images: Iterable<TextureSource>) {
  const sources = new Set(textures.map((t) => t.id));
  for (const image of images) sources.add(textureId(image.hash));
  const byId = new Map<string, FinishRecord>();
  for (const record of records ?? []) {
    if (!record || typeof record !== "object") throw Error("Invalid finish record");
    const { id, source, placement: p } = record;
    if (!sources.has(source)) throw Error("Missing finish image");
    if (!id || typeof id !== "string" || sources.has(id) || byId.has(id)) throw Error("Invalid finish ID");
    if (
      !p || typeof p !== "object" ||
      !(p.width > 0 && p.height > 0) ||
      !Array.isArray(p.origin) ||
      p.origin.length !== 2 ||
      ![p.width, p.height, p.angle, ...p.origin].every(Number.isFinite) ||
      ![p.flipU, p.flipV].every((v) => v === undefined || typeof v === "boolean")
    )
      throw Error("Invalid finish placement");
    byId.set(id, record);
  }
  return byId;
}

// Editing creates a new reference so undo can still select the old one.
// Only the current document and instance bindings belong in the archive.
export function usedFinishes(
  records: ReadonlyMap<string, FinishRecord>,
  images: ReadonlyMap<string, TextureSource>,
  materials: readonly { render_material_id?: string | null }[],
  instances: readonly Pick<Instance, "finish" | "zones">[],
) {
  const sources = new Set<string>();
  const finishes = new Set<FinishRecord>(),
    files = new Set<TextureSource>();
  function include(id?: string | null) {
    if (!id) return;
    const record = records.get(id);
    if (record) finishes.add(record);
    const source = record?.source ?? id;
    sources.add(source);
    if (record?.pbr) {
      const item = images.get(record.pbr.set) as import("./textureLibrary").LibraryTexture | undefined;
      if (item?.pbr) {
        files.add(item);
        files.add(item.pbr.detail);
        return;
      }
    }
    const image = images.get(source);
    if (image) files.add(image);
  }
  for (const material of materials) include(material.render_material_id);
  for (const instance of instances) {
    include(instance.finish);
    for (const binding of Object.values(instance.zones ?? {})) include(binding);
  }
  return { textures: [...files], finishes: [...finishes], responses: snapshotResponse(sources) };
}
