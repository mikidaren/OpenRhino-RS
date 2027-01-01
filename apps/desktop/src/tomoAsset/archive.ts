import {digest} from "./digest";
import {validateAssetGlbEnvelope} from "./glbEnvelope";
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
const isSafeLength = (n: unknown) => typeof n === "number" && Number.isSafeInteger(n) && n >= 0;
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
  const ids = [...new Set(instances.map((i) => i.id))];
  const items = ids.map((id) => {
    const entry = library.get(id);
    if (!entry || typeof entry !== "object") throw Error("Missing asset library entry");
    const { file, name, folder } = entry;
    if (!(file instanceof Blob)) throw Error("Invalid asset file");
    if (typeof name !== "string" || typeof folder !== "string") throw Error("Invalid asset metadata");
    files.push(file);
    return { id, name, folder, length: file.size };
  });
  const unique = new Map<string, TextureSource>();
  for (const texture of usedTextures) if (texture && !unique.has(texture.hash)) unique.set(texture.hash, texture);
  const textures = Array.from(unique.values(), ({ hash, name, file }) => {
    if (typeof hash !== "string" || typeof name !== "string" || !(file instanceof Blob)) throw Error("Invalid texture source");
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
  if (!(blob instanceof Blob)) throw Error("Invalid asset blob");
  if (blob.size < 12) throw Error("Truncated TOMO Asset");
  const headerBuffer = await blob.slice(0, 12).arrayBuffer();
  const h = new DataView(headerBuffer);
  if (h.getUint32(0, true) !== magic) throw Error("Unknown TOMO Asset format");
  const indexLength = h.getUint32(4, true);
  const projectLength = h.getUint32(8, true);
  if (indexLength <= 0 || 12 + indexLength > blob.size) throw Error("Invalid asset index length");
  const indexEnd = 12 + indexLength;
  if (projectLength < 0 || indexEnd + projectLength > blob.size) throw Error("Invalid project length");
  const filesStart = indexEnd + projectLength;
  let indexText: string;
  try {
    indexText = new TextDecoder("utf-8", { fatal: true }).decode(await blob.slice(12, indexEnd).arrayBuffer());
  } catch {
    throw Error("Invalid UTF-8 asset index");
  }
  let parsed: any;
  try {
    parsed = JSON.parse(indexText);
  } catch {
    throw Error("Invalid JSON asset index");
  }
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) throw Error("Invalid asset index");
  const {
    items: entries,
    instances,
    textures: images = [],
    finishes = [],
    responses = [],
    emission = [],
  } = parsed;
  if (!Array.isArray(entries)) throw Error("Invalid asset items");
  if (!Array.isArray(instances)) throw Error("Invalid asset instances");
  if (!Array.isArray(images)) throw Error("Invalid asset textures");
  if (!Array.isArray(finishes)) throw Error("Invalid asset finishes");
  if (!Array.isArray(responses)) throw Error("Invalid finish responses");
  if (!Array.isArray(emission)) throw Error("Invalid emission strengths");
  const ids = new Set<string>(),
    keys = new Set<string>();
  let offset = filesStart;
  const items = entries.map((entry) => {
    if (!entry || typeof entry !== "object" || Array.isArray(entry)) throw Error("Invalid resource");
    const { id, name, folder, length } = entry as any;
    if (
      !/^[a-f0-9]{64}$/.test(id) ||
      ids.has(id) ||
      typeof name !== "string" ||
      typeof folder !== "string" ||
      !isSafeLength(length) ||
      length < 20
    )
      throw Error("Invalid resource");
    if (offset + length > blob.size) throw Error("Incomplete asset package");
    ids.add(id);
    const file = blob.slice(offset, offset + length);
    offset += length;
    return { id, name, folder, file, favorite: false };
  });
  const imageIds = new Set<string>();
  const textures = images.map((image) => {
    if (!image || typeof image !== "object" || Array.isArray(image)) throw Error("Invalid texture resource");
    const { hash, name, type, length } = image as any;
    if (
      !/^[a-f0-9]{64}$/.test(hash) ||
      imageIds.has(hash) ||
      typeof name !== "string" ||
      !["image/jpeg", "image/png", "image/webp"].includes(type) ||
      !isSafeLength(length) ||
      length <= 0
    )
      throw Error("Invalid texture resource");
    if (offset + length > blob.size) throw Error("Incomplete asset package");
    imageIds.add(hash);
    const file = blob.slice(offset, offset + length, type);
    offset += length;
    return { hash, name, file };
  });
  if (offset !== blob.size || !Array.isArray(instances)) throw Error("Incomplete asset package");
  for (const i of instances) {
    if (!i || typeof i !== "object" || Array.isArray(i)) throw Error("Invalid instance");
    if (
      !ids.has(i.id) ||
      keys.has(i.key) ||
      ![i.family, i.layer, i.key].every((s) => typeof s === "string") ||
      !vector(i.point, 3) ||
      !vector(i.plane, 4) ||
      !i.mount ||
      typeof i.mount !== "object" ||
      Array.isArray(i.mount) ||
      !vector(i.mount.base, 3) ||
      ![i.angle, i.scale, i.mount.size, i.mount.turn].every(Number.isFinite) ||
      i.scale <= 0 ||
      (i.stretch !== undefined && (!vector(i.stretch, 3) || i.stretch.some((n: number) => n <= 0))) ||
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
      (r) =>
        !r ||
        typeof r !== "object" ||
        Array.isArray(r) ||
        typeof r.source !== "string" ||
        ![r.normal, r.variation].every((v) => Number.isFinite(v) && v >= 0 && v <= 2),
    )
  )
    throw Error("Invalid finish response");
  if (
    emission.some(
      (e) => !e || typeof e !== "object" || Array.isArray(e) || typeof e.material !== "string" || !Number.isFinite(e.strength) || e.strength <= 0,
    )
  )
    throw Error("Invalid emission strength");
  return {
    project: blob.slice(indexEnd, indexEnd + projectLength),
    assets: { items, instances, textures, finishes, responses, emission },
  };
}
/** Prior to project adoption, reject damaged or externally-referencing
 * resources. Read one source at a time; no scene/GPU allocation or mutation.
 * Rendering still decodes the embedded GLB/image with the ordinary loader. */
export async function validatePackagedResources(assets:ProjectAssets,current:()=>boolean){
  for(const item of assets.items){
    if(!current())return;
    const bytes=await item.file.arrayBuffer();
    if(!current())return;
    if(await digest(bytes)!==item.id)throw Error("Asset checksum mismatch.");
    validateAssetGlbEnvelope(bytes);
  }
  for(const texture of assets.textures??[]){
    if(!current())return;
    const bytes=await texture.file.arrayBuffer();
    if(!current())return;
    if(await digest(bytes)!==texture.hash)throw Error("Texture checksum mismatch.");
  }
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