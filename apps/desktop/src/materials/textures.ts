import type { FinishRecord } from "./finishRecords";
import { textureLibrary, type LibraryTexture } from "./textureLibrary";
import { textureId, previewTexture, type TextureSource } from "./localTexture";

// Poly Haven CC0. Source credits and derivation in public/finishes/CREDITS.txt.
// Stable render_material_id values survive translations, renaming and project saves.
export const textures = [
  {
    id: "ddf385b0-325d-54df-bd0a-3dfc0fa49e0a",
    asset: "plywood",
    name: "Plywood",
    zh: "胶合板",
    group: "wood",
    color: "#7e6140",
    metres: 0.5,
    roughness: 0.75,
    metalness: 0,
  },
  {
    id: "6c208414-78a5-532c-bc3e-058b4087d3c9",
    asset: "laminate_floor_02",
    name: "Laminate Floor 02",
    zh: "复合木地板",
    group: "wood",
    color: "#9c8164",
    metres: 1.7,
    roughness: 0.38,
    metalness: 0,
  },
  {
    id: "2ad8cd55-6841-58ee-8739-87d42f25bbce",
    asset: "concrete_floor_worn_001",
    name: "Concrete Floor Worn 001",
    zh: "磨旧混凝土地坪",
    group: "concrete",
    color: "#565654",
    metres: 3.0,
    roughness: 0.54,
    metalness: 0,
  },
  {
    id: "85919b07-1315-5a7c-8e9a-e5ff94ce155a",
    asset: "beige_wall_001",
    name: "Beige Wall 001",
    zh: "米色灰泥",
    group: "wall",
    color: "#9e8c78",
    metres: 3.0,
    roughness: 0.62,
    metalness: 0,
  },
  {
    id: "50c27224-1f10-5623-8d03-7cffc637a660",
    asset: "oak_veneer_01",
    name: "Oak Veneer 01",
    zh: "橡木饰面",
    group: "wood",
    color: "#a17e57",
    metres: 1.83,
    roughness: 0.53,
    metalness: 0,
  },
  {
    id: "9d8dce5c-115b-5fe3-8bb8-fafa5a9d2ec1",
    asset: "asphalt_02",
    name: "Asphalt 02",
    zh: "沥青路面",
    group: "ground",
    color: "#5a5a54",
    metres: 3.0,
    roughness: 0.77,
    metalness: 0,
  },
  {
    id: "934ac704-de74-5f69-8493-b166452e5096",
    asset: "fabric_pattern_07",
    name: "Fabric Pattern 07",
    zh: "红色织物",
    group: "textile",
    color: "#9a5955",
    metres: 0.4,
    roughness: 0.64,
    metalness: 0,
  },
  {
    id: "de6e3acd-a4d1-5fa3-aafb-06504e638dad",
    asset: "marble_01",
    name: "Marble 01",
    zh: "大理石",
    group: "stone",
    color: "#b19d79",
    metres: 1.5,
    roughness: 0.51,
    metalness: 0,
  },
  {
    id: "64cb0239-b833-53fb-ac6e-ddd6b4f7a4c3",
    asset: "metal_plate",
    name: "Metal Plate",
    zh: "金属板",
    group: "metal",
    color: "#3d321c",
    metres: 0.5,
    roughness: 0.59,
    metalness: 0.86,
  },
  {
    id: "9f108c0c-c254-5c18-abb4-0353cf499400",
    asset: "white_plaster_02",
    name: "White Plaster 02",
    zh: "白色抹灰",
    group: "wall",
    color: "#8e887b",
    metres: 1.0,
    roughness: 0.91,
    metalness: 0,
  },
  {
    id: "d72168bc-2a9e-5df6-8e2a-0239a706c09a",
    asset: "red_brick",
    name: "Red Brick",
    zh: "红砖墙",
    group: "brick",
    color: "#8e6750",
    metres: 1.4,
    roughness: 0.92,
    metalness: 0,
  },
  {
    id: "ad302df9-7244-5961-a4d5-9267e9368b4c",
    asset: "granite_tile",
    name: "Granite Tile",
    zh: "花岗岩砖",
    group: "stone",
    color: "#4e4e4f",
    metres: 2.3,
    roughness: 0.54,
    metalness: 0,
  },
].map((t, slot) => ({ ...t, slot, url: import.meta.env.BASE_URL + "finishes/" + t.asset + ".webp" }));
// A placement owns its document identity, never a second sampler or atlas layer.
const records = new Map<string, FinishRecord>();
export function librarySource(id: string) {
  const row = records.get(id);
  return row?.pbr?.set ?? row?.source ?? id;
}
export function registerPbr(image: LibraryTexture) {
  if (!image.pbr) return image.id;
  const { width, height, masked, detail } = image.pbr;
  records.set(image.id, {
    id: image.id, source: textureId(image.hash),
    pbr: { detail: textureId(detail.hash), set: image.id, masked },
    placement: { width, height, origin: [0, 0], angle: 0 },
  });
  return image.id;
}
export function placeFinish(source: string, placement: FinishRecord["placement"]) {
  const id = crypto.randomUUID();
  const original = records.get(source);
  records.set(id, { ...original, id, source: original?.source ?? source, placement });
  return id;
}
export const projectFinishes: ReadonlyMap<string, FinishRecord> = records;
export function textureById(
  id?: string | null,
): (FinishTexture & { placement?: FinishRecord["placement"] }) | undefined {
  if (!id) return;
  const record = records.get(id);
  const source = librarySource(id);
  const tile = textures.find((t) => t.id === source) ?? localFinish(source);
  return tile && record ? { ...tile, placement: record.placement } : tile;
}
export type FinishTexture = (typeof textures)[number] & { detail?: string; masked?: boolean };

const active = new Map<string, FinishTexture>();
export function activeTextures() {
  return [...active.values()];
}

function localFinish(id: string) {
  const tile = active.get(id);
  if (tile) return tile;
  const image = textureLibrary.snapshot().get(id);
  if (!image) return;
  const entry: FinishTexture = {
    id,
    detail: image.pbr && URL.createObjectURL(image.pbr.detail.file),
    masked: image.pbr?.masked,
    asset: image.name,
    name: image.name,
    zh: image.name,
    group: "local",
    color: "#ffffff",
    metres: 1,
    roughness: 0.65,
    metalness: 0,
    slot: textures.length + active.size,
    url: URL.createObjectURL(image.file),
  };
  active.set(id, entry);
  return entry;
}

export function restoreTextures(images: TextureSource[], finishes: FinishRecord[] = []) {
  records.clear();
  const safeImages = Array.isArray(images) ? images : [];
  const safeFinishes = Array.isArray(finishes) ? finishes : [];
  for (const record of safeFinishes) if (record && record.id) records.set(record.id, record);
  for (const entry of active.values()) {
    URL.revokeObjectURL(entry.url);
    if (entry.detail) URL.revokeObjectURL(entry.detail);
  }
  active.clear();
  const entries = safeImages.map((source) => ({
    ...source,
    id: textureId(source.hash),
    width: 0,
    height: 0,
    thumb: "",
  }));
  const files = new Map(entries.map(e => [e.id, e]));
  const sets = new Map<string, LibraryTexture>();
  const companions = new Set<string>();
  for (const row of safeFinishes) {
    if (!row.pbr) continue;
    const { detail, set, masked } = row.pbr;
    const image = files.get(row.source), data = files.get(detail);
    if (!image || !data) continue;
    companions.add(detail);
    companions.add(row.source);
    const { width, height } = row.placement;
    const tile = { ...image, id: set, pbr: { detail: data, width, height, masked } };
    sets.set(set, tile);
    if (!records.has(set)) registerPbr(tile);
  }
  const library = [...entries.map(e => ({ ...e, companion: companions.has(e.id) })), ...sets.values()];
  textureLibrary.restore(library);
  if (typeof createImageBitmap === "function") void loadThumbnails(library);
}

async function loadThumbnails(images: LibraryTexture[]) {
  for (const image of images) {
    if (textureLibrary.snapshot().get(image.id) !== image) return;
    try {
      const preview = await previewTexture(image);
      textureLibrary.updatePreview(image, preview);
    } catch {
      /* skip corrupt thumbnail */
    }
  }
}
