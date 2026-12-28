import type { EmissionStrength } from "../materials/emission";
import type { FinishResponse } from "../materials/detailSettings";
import { indexFinishes, type FinishRecord } from "../materials/finishRecords";
import type { TextureSource } from "../materials/localTexture";
export type Point = [number, number, number];
export type Item = { id: string; name: string; folder: string; favorite: boolean; file: Blob };
export type Mount = { base: Point; turn: number; size: number };
export type Instance = {
  key: string;
  id: string;
  family: string;
  layer: string;
  point: Point;
  plane: [number, number, number, number];
  angle: number;
  scale: number;
  stretch?: Point;
  color?: string;
  finish?: string;
  zones?: Record<number, string>;
  mount: Mount;
};
export type ProjectAssets = {
  items: Item[];
  instances: Instance[];
  textures?: TextureSource[];
  finishes?: FinishRecord[];
  responses?: FinishResponse[];
  emission?: EmissionStrength[];
};
const magic = 0x31415354; // TSA1, little endian
export function pack(
  text: string,
  instances: Instance[],
  library: Map<string, Item>,
  usedTextures: Iterable<TextureSource> = [],
  finishes: readonly FinishRecord[] = [],
  responses: readonly FinishResponse[] = [],
  emission: readonly EmissionStrength[] = [],
) {
  const project = new Blob([text]),
    files: Blob[] = [];
  const items = [...new Set(instances.map((i) => i.id))].map((id) => {
    const { file, name, folder } = library.get(id)!;
    files.push(file);
    return { id, name, folder, length: file.size };
  });
  const unique = new Map<string, TextureSource>();
  for (const texture of usedTextures) if (!unique.has(texture.hash)) unique.set(texture.hash, texture);
  const textures = Array.from(unique.values(), ({ hash, name, file }) => {
    files.push(file);
    return { hash, name, type: file.type, length: file.size };
  });
  if (finishes.length) indexFinishes(finishes, unique.values());
  const index = new Blob([
    JSON.stringify({
      items,
      instances,
      textures: textures.length ? textures : undefined,
      finishes: finishes.length ? finishes : undefined,
      responses: responses.length ? responses : undefined,
      emission: emission.length ? emission : undefined,
    }),
  ]);
  const h = new DataView(new ArrayBuffer(12));
  [magic, index.size, project.size].forEach((n, i) => h.setUint32(i * 4, n, true));
  return new Blob([h, index, project, ...files], { type: "application/octet-stream" });
}
const vector = (v: unknown, n: number) => Array.isArray(v) && v.length === n && v.every(Number.isFinite);
export async function unpack(blob: Blob) {
  const h = new DataView(await blob.slice(0, 12).arrayBuffer());
  if (h.getUint32(0, true) !== magic) throw Error("Unknown TOMO Asset format");
  const end = 12 + h.getUint32(4, true);
  let offset = end + h.getUint32(8, true);
  const {
    items: entries,
    instances,
    textures: images = [],
    finishes = [],
    responses = [],
    emission = [],
  } = JSON.parse(await blob.slice(12, end).text()) as {
    items: (Omit<Item, "file" | "favorite"> & { length: number })[];
    instances: Instance[];
    finishes?: FinishRecord[];
    responses?: FinishResponse[];
    emission?: EmissionStrength[];
    textures?: { hash: string; name: string; type: string; length: number }[];
  };
  const ids = new Set<string>(),
    keys = new Set<string>();
  const items = entries.map(({ id, name, folder, length }) => {
    if (
      !/^[a-f0-9]{64}$/.test(id) ||
      ids.has(id) ||
      typeof name !== "string" ||
      typeof folder !== "string" ||
      !Number.isSafeInteger(length) ||
      length < 20
    )
      throw Error("Invalid resource");
    ids.add(id);
    const file = blob.slice(offset, offset + length);
    offset += length;
    return { id, name, folder, file, favorite: false };
  });
  const imageIds = new Set<string>();
  const textures = images.map(({ hash, name, type, length }) => {
    if (
      !/^[a-f0-9]{64}$/.test(hash) ||
      imageIds.has(hash) ||
      typeof name !== "string" ||
      !["image/jpeg", "image/png", "image/webp"].includes(type) ||
      !Number.isSafeInteger(length) ||
      length <= 0
    )
      throw Error("Invalid texture resource");
    imageIds.add(hash);
    const file = blob.slice(offset, offset + length, type);
    offset += length;
    return { hash, name, file };
  });
  if (offset !== blob.size || !Array.isArray(instances)) throw Error("Incomplete asset package");
  for (const i of instances) {
    if (
      !ids.has(i.id) ||
      keys.has(i.key) ||
      ![i.family, i.layer, i.key].every((s) => typeof s === "string") ||
      !vector(i.point, 3) ||
      !vector(i.plane, 4) ||
      !vector(i.mount.base, 3) ||
      ![i.angle, i.scale, i.mount.size, i.mount.turn].every(Number.isFinite) ||
      i.scale <= 0 ||
      (i.stretch !== undefined && (!vector(i.stretch, 3) || i.stretch.some((n) => n <= 0))) ||
      i.mount.size <= 0 ||
      (i.zones !== undefined &&
        (!i.zones ||
          typeof i.zones !== "object" ||
          Array.isArray(i.zones) ||
          Object.entries(i.zones).some(([k, v]) => !/^\d+$/.test(k) || typeof v !== "string"))) ||
      (i.finish !== undefined && typeof i.finish !== "string") ||
      (i.color !== undefined && !/^#[a-f0-9]{6}$/i.test(i.color))
    )
      throw Error("Invalid instance");
    keys.add(i.key);
  }
  if (finishes.length) indexFinishes(finishes, textures);
  if (
    !Array.isArray(responses) ||
    responses.some(
      ({ source, normal, variation }) =>
        typeof source !== "string" ||
        ![normal, variation].every((v) => Number.isFinite(v) && v >= 0 && v <= 2),
    )
  )
    throw Error("Invalid finish response");
  if (
    emission.some(
      ({ material, strength }) => typeof material !== "string" || !Number.isFinite(strength) || strength <= 0,
    )
  )
    throw Error("Invalid emission strength");
  return {
    project: blob.slice(end, end + h.getUint32(8, true)),
    assets: { items, instances, textures, finishes, responses, emission },
  };
}
export function replace(
  items: Instance[],
  selected: Instance,
  id: string,
  mount: Mount,
  all: boolean,
  keys = new Set([selected.key]),
) {
  return items.map((i) =>
    (all ? i.family === selected.family : keys.has(i.key))
      ? {
          ...i,
          id,
          family: i.family === i.id ? id : i.family,
          mount,
          zones: i.id === id ? i.zones : undefined,
        }
      : i,
  );
}
