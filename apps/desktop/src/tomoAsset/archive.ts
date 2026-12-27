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
export type ProjectAssets = { items: Item[]; instances: Instance[] };
const magic = 0x31415354; // TSA1, little endian
export function pack(text: string, instances: Instance[], library: Map<string, Item>) {
  const project = new Blob([text]),
    files: Blob[] = [];
  const items = [...new Set(instances.map((i) => i.id))].map((id) => {
    const { file, name, folder } = library.get(id)!;
    files.push(file);
    return { id, name, folder, length: file.size };
  });
  const index = new Blob([JSON.stringify({ items, instances })]);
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
  const { items: entries, instances } = JSON.parse(await blob.slice(12, end).text()) as {
    items: (Omit<Item, "file" | "favorite"> & { length: number })[];
    instances: Instance[];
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
  return { project: blob.slice(end, end + h.getUint32(8, true)), assets: { items, instances } };
}
export function replace(items: Instance[], selected: Instance, id: string, mount: Mount, all: boolean) {
  const family = selected.family === selected.id ? id : selected.family;
  return items.map((i) =>
    (all ? i.family === selected.family : i.key === selected.key)
      ? { ...i, id, family, mount, zones: i.id === id ? i.zones : undefined }
      : i,
  );
}
