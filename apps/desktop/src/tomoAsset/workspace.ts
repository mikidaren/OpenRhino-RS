import { relocate, rotateSet } from "./group";
import { restoreEmission, usedEmission } from "../materials/emission";
import { textureLibrary } from "../materials/textureLibrary";
import { responseRevision, restoreResponse } from "../materials/detailSettings";
import { usedFinishes } from "../materials/finishRecords";
import { projectFinishes, restoreTextures } from "../materials/textures";
import { clearLocalMaps } from "../materials/mapping";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import { releaseOverrides, releaseDefinition } from "./resources";
import { convertAssetFile } from "./convert";
import { useSyncExternalStore } from "react";
import type { Instance, Item, ProjectAssets, Mount } from "./archive";
import { pack, replace } from "./archive";
import { decode, digest, defaultMount, display, type Model } from "./model";
import { Vector3, Quaternion, type Mesh } from "three";
function arrayPoint(i: Instance, spacing: number) {
  return new Vector3(spacing, 0, 0)
    .applyAxisAngle(new Vector3(0, 0, 1), ((i.angle + i.mount.turn) * Math.PI) / 180)
    .applyQuaternion(new Quaternion(...i.plane))
    .add(new Vector3(...i.point))
    .toArray();
}

async function library() {
  const db = await new Promise<IDBDatabase>((resolve, reject) => {
    const req = indexedDB.open("tomo-assets", 1);
    req.onupgradeneeded = () => req.result.createObjectStore("library", { keyPath: "id" });
    req.onsuccess = () => resolve(req.result);
    req.onerror = () => reject(req.error);
  });
  return (item?: Item | string) =>
    new Promise<Item[]>((resolve, reject) => {
      const tx = db.transaction("library", item ? "readwrite" : "readonly"),
        store = tx.objectStore("library");
      const req = typeof item === "string" ? store.delete(item) : item ? store.put(item) : store.getAll();
      tx.oncomplete = () => resolve(item ? [] : (req.result as Item[]));
      tx.onabort = () => reject(tx.error);
    });
}
export class Workspace {
  constructor(
    private readonly documentRevision: () => number = () => 0,
    private readonly projection?: () => KernelReadProjectionV2 | undefined,
  ) {}
  usedResources() {
    const graph = this.projection?.()?.documentGraph;
    const materials = graph?.status === "ready" ? graph.materials : [];
    return {
      ...usedFinishes(projectFinishes, textureLibrary.snapshot(), materials, this.instances),
      emission: usedEmission(materials),
    };
  }
  resources(text: string) {
    const { textures, finishes, responses, emission } = this.usedResources();
    if (this.instances.length || textures.length || finishes.length || responses.length || emission.length)
      return pack(text, this.instances, this.items, textures, finishes, responses, emission);
  }
  private historyRevision = -1;
  private recent = 0;
  unit = 1;
  items = new Map<string, Item>();
  private builtins = new Set<string>();
  private local = new Set<string>();
  private removed = new Map<string, Item>();
  models = new Map<string, Model>();
  mounts = new Map<string, Mount>();
  instances: Instance[] = [];
  private instanceEdits = 0;
  get editNumber() {
    return this.instanceEdits + responseRevision();
  }
  past: Instance[][] = [];
  future: Instance[][] = [];
  selection = new Set<string>();
  get selected() {
    return [...this.selection][this.selection.size - 1] ?? "";
  }
  set selected(key: string) {
    this.selection = new Set(key ? [key] : []);
  }
  boxing = false;
  activeLayer = "";
  focus = "";
  armed = "";
  mounting: import("./mounting").Mounting = "workplane";
  manager = false;
  fit?: () => void;
  strip = false;
  moving = false;
  copying = false;
  message = "";
  importing = "";
  private revision = 0;
  private listeners = new Set<() => void>();
  private pending = new Map<string, Promise<void>>();
  private db?: ReturnType<typeof library>;
  private startup?: Promise<void>;
  subscribe = (f: () => void) => {
    this.listeners.add(f);
    return () => {
      this.listeners.delete(f);
    };
  };
  snapshot = () => this.revision;
  notify = () => {
    this.revision++;
    this.listeners.forEach((f) => f());
  };
  fail = (err: unknown) => {
    this.message = String(err);
    this.notify();
  };
  projectName(graph: string | undefined, empty: string | undefined, project: string) {
    return this.instances.length && graph === empty ? project : graph?.trim() || project || "Untitled";
  }
  get current() {
    const key = this.selected;
    return this.instances.find((i) => i.key === key);
  }
  get mount() {
    return this.mounts.get(this.focus) ?? defaultMount();
  }
  start() {
    this.startup ??= this.init().catch(this.fail);
  }
  private async init() {
    this.db = library();
    const saved = await (await this.db)();
    for (const item of saved) {
      this.local.add(item.id);
      this.items.set(item.id, item);
    }
    this.notify();
    await Promise.all(
      [
        ["reed", "Reed · 餐椅", "座椅"],
        ["frame", "Frame · 餐桌", "桌几"],
        ["halo", "Halo · 落地灯", "照明"],
        ["fern", "Fern · 盆栽", "绿植"],
        ["walker", "Walker · 行人", "人物"],
        ["linden", "Linden · 椴树", "绿植"],
        ["hedge", "Hedge · 灌木", "绿植"],
        ["tour", "Tour · 轿车", "交通"],
        ["loft", "Loft · 双人沙发", "座椅"],
      ].map(async ([slug, name, folder]) => {
        const res = await fetch(import.meta.env.BASE_URL + "tomo-assets/" + slug + ".glb");
        if (!res.ok) throw Error(name);
        const file = await res.blob(),
          id = await digest(await file.arrayBuffer());
        this.builtins.add(id);
        if (!this.items.has(id)) this.items.set(id, { id, name, folder, file, favorite: false });
        this.notify();
      }),
    );
  }
  load(id: string) {
    if (this.models.has(id)) return Promise.resolve();
    if (!this.pending.has(id)) {
      const file = this.items.get(id)!.file;
      this.pending.set(
        id,
        file
          .arrayBuffer()
          .then(async (bytes) => {
            if ((await digest(bytes)) !== id) throw Error("Asset checksum mismatch");
            const model = await decode(bytes);
            if (!this.items.has(id) || this.models.has(id)) return releaseDefinition(model);
            this.models.set(id, model);
            this.notify();
          })
          .catch(this.fail)
          .finally(() => this.pending.delete(id)),
      );
    }
    return this.pending.get(id)!;
  }
  async save(item: Item) {
    this.db ??= library();
    await (
      await this.db
    )(item);
    this.local.add(item.id);
    this.items.set(item.id, item);
    this.notify();
  }
  isLocal(id: string) {
    return this.local.has(id) && !this.builtins.has(id);
  }
  rename(id: string, value: string) {
    const item = this.items.get(id)!;
    const name = value.trim();
    if (name && name !== item.name) return this.save({ ...item, name });
  }
  private forget(id: string) {
    const model = this.models.get(id);
    if (model) releaseDefinition(model);
    this.models.delete(id);
    this.items.delete(id);
    this.mounts.delete(id);
    if (this.focus === id) this.focus = "";
    if (this.armed === id) this.armed = "";
  }
  async removeLocal(id: string) {
    if (!this.isLocal(id) || this.instances.some((i) => i.id === id)) return false;
    const item = this.items.get(id)!;
    this.local.delete(id);
    // Undo can bring an instance back into this document without rewriting the library.
    if ([...this.past, ...this.future].some((list) => list.some((i) => i.id === id)))
      this.removed.set(id, item);
    this.forget(id);
    this.notify();
    try {
      await (
        await this.db!
      )(id);
    } catch (error) {
      this.local.add(id);
      this.items.set(id, item);
      this.notify();
      throw error;
    }
    return true;
  }
  async importFiles(files: File[]) {
    const errors: string[] = [];
    this.message = "";
    for (const source of files) {
      this.importing = source.name;
      this.notify();
      try {
        const convert = /\.(step|stp|skp)$/i.test(source.name);
        await this.import(convert ? await convertAssetFile(source) : source);
      } catch (e) {
        errors.push(source.name + " · " + (e instanceof Error ? e.message : String(e)));
      }
    }
    this.importing = "";
    this.message = errors.join(" · ");
    this.notify();
  }
  async import(file: File) {
    const bytes = await file.arrayBuffer(),
      id = await digest(bytes);
    if (!this.models.has(id)) this.models.set(id, await decode(bytes));
    await this.save(
      this.items.get(id) ?? {
        id,
        file,
        name: file.name.replace(/\.glb$/i, ""),
        folder: "我的资产",
        favorite: false,
      },
    );
    this.focus = id;
    this.message = "";
    this.notify();
  }
  restore(p: ProjectAssets = { instances: [], items: [] }) {
    clearLocalMaps();
    restoreTextures(p.textures ?? [], p.finishes);
    restoreResponse(p.responses ?? []);
    restoreEmission(p.emission ?? []);
    prune(this, new Set());
    this.removed.clear();
    for (const id of this.items.keys()) if (!this.local.has(id) && !this.builtins.has(id)) this.forget(id);
    for (const item of p.items) if (!this.items.has(item.id)) this.items.set(item.id, item);
    this.recent = 0;
    this.historyRevision = -1;
    this.instances = p.instances;
    this.past = [];
    this.future = [];
    this.cancel();
  }
  cancel() {
    this.boxing = false;
    this.selected = this.armed = "";
    this.moving = this.copying = false;
    this.notify();
  }
  commit(next: Instance[]) {
    this.instanceEdits++;
    const revision = this.documentRevision();
    this.recent = this.historyRevision === revision ? this.recent + 1 : 1;
    this.historyRevision = revision;
    this.past.push(this.instances);
    this.future = [];
    prune(this, new Set(next));
    this.instances = next;
    this.moving = this.copying = false;
    this.armed = "";
    this.notify();
  }
  // Only route consecutive asset edits here. A CAD edit hands history back to the document.
  undoLatest(redo: boolean) {
    return (
      this.historyRevision === this.documentRevision() && (redo || this.recent > 0) && this.history(redo)
    );
  }
  history(redo: boolean) {
    const next = (redo ? this.future : this.past).pop();
    if (!next) return false;
    if (this.historyRevision === this.documentRevision())
      this.recent = Math.max(0, this.recent + (redo ? 1 : -1));
    (redo ? this.past : this.future).push(this.instances);
    this.instanceEdits++;
    prune(this, new Set(next));
    for (const { id } of next)
      if (!this.items.has(id) && this.removed.has(id)) this.items.set(id, this.removed.get(id)!);
    this.instances = next;
    this.cancel();
    return true;
  }
  transform(patch: Partial<Instance>, copy: boolean) {
    const anchor = this.current!;
    const move =
      this.selection.size > 1
        ? relocate(anchor, { ...anchor, ...patch })
        : (item: Instance) => ({ ...item, ...patch });
    if (!copy) {
      this.commit(this.instances.map((i) => (this.selection.has(i.key) ? move(i) : i)));
      return;
    }
    const copies = new Map<string, Instance>();
    for (const i of this.instances) {
      if (this.selection.has(i.key)) copies.set(i.key, { ...move(i), key: crypto.randomUUID() });
    }
    this.selection = new Set([...this.selection].map((key) => copies.get(key)!.key));
    this.commit([...this.instances, ...copies.values()]);
  }
  rotate(degrees: number) {
    if (this.selection.size === 1) this.edit({ angle: this.current!.angle + degrees });
    else this.commit(rotateSet(this.instances, this.selection, degrees));
  }
  line(count: number, spacing: number) {
    const source = this.current!;
    const copies = Array.from({ length: count - 1 }, (_, index) => ({
      ...source,
      key: crypto.randomUUID(),
      point: arrayPoint(source, spacing * (index + 1)),
    }));
    this.commit([...this.instances, ...copies]);
  }
  edit(patch: Partial<Instance>) {
    this.commit(this.instances.map((i) => (this.selection.has(i.key) ? { ...i, ...patch } : i)));
  }
  paint(key: string, zone: number, value: string, all: boolean) {
    const source = this.instances.find((i) => i.key === key)!;
    const next = this.instances.map((i) => {
      if (i !== source && (!all || i.family !== source.family || i.id !== source.id)) return i;
      if (zone === -1)
        return {
          ...i,
          finish: value && !value.startsWith("#") ? value : undefined,
          color: value.startsWith("#") ? value : undefined,
        };
      const zones = { ...i.zones };
      if (value) zones[zone] = value;
      else delete zones[zone];
      return { ...i, zones: Object.keys(zones).length ? zones : undefined };
    });
    this.commit(next);
  }
  losesZones(all: boolean) {
    const i = this.current!;
    return this.instances.some(
      (j) => (all ? j.family === i.family : this.selection.has(j.key)) && j.id !== this.focus && !!j.zones,
    );
  }
  swap(all: boolean) {
    const i = this.current!;
    this.manager = false;
    this.commit(replace(this.instances, i, this.focus, this.mount, all, this.selection));
  }
  select(key: string, extend = false) {
    this.boxing = false;
    if (!extend) this.selected = key;
    else {
      this.selection = new Set(this.selection);
      if (!this.selection.delete(key)) this.selection.add(key);
    }
    if (this.current) this.focus = this.current.id;
    this.notify();
  }
  selectMany(keys: string[], extend: boolean) {
    this.boxing = false;
    this.selection = new Set(extend ? [...this.selection, ...keys] : keys);
    if (this.current) this.focus = this.current.id;
    this.notify();
  }
  command(cmd: string) {
    if (!this.current) return false;
    switch (cmd.toLowerCase()) {
      case "copy":
      case "move":
        this.boxing = false;
        this.copying = cmd.toLowerCase() === "copy";
        this.moving = true;
        this.notify();
        break;
      case "rotate":
        this.rotate(15);
        break;
      case "delete":
        const keep = this.instances.filter((i) => !this.selection.has(i.key));
        this.selected = "";
        this.commit(keep);
        break;
      default:
        return false;
    }
    return true;
  }
}
export function useWorkspace(w: Workspace) {
  useSyncExternalStore(w.subscribe, w.snapshot, w.snapshot);
  return w;
}
export type Context = {
  w: Workspace;
  gumball?: boolean;
  release?: () => void;
  unit: number;
  layer: string;
  hidden: Set<string>;
};
export function visible({ w, hidden }: Context) {
  return w.instances.filter((i) => !hidden.has(i.layer));
}
// Instance records are immutable across edits. Unchanged placements keep
// their full-detail surfaces when a neighbouring chair changes finish.
type Projection = { look?: import("../scenes/options").AssetLook; unit: number; model: Model; meshes: Mesh[] };
export type ProjectionCache = Map<Instance, Projection>;
const projected = new WeakMap<Workspace, ProjectionCache>();
export function releaseProjectionCache(cache: ProjectionCache) {
  cache.forEach((entry) => releaseOverrides(entry.meshes));
  cache.clear();
}
function prune(w: Workspace, keep: Set<Instance>) {
  const cache = projected.get(w);
  cache?.forEach((entry, instance) => {
    if (!keep.has(instance)) {
      releaseOverrides(entry.meshes);
      cache.delete(instance);
    }
  });
}
export function fullMeshes(ctx: Context, isolatedCache?: ProjectionCache, looks?: Record<string, import("../scenes/options").AssetLook>) {
  const previous = isolatedCache ?? projected.get(ctx.w);
  const active = new Map<Instance, Projection>();
  const out: Mesh[] = [];
  for (const i of visible(ctx)) {
    const model = ctx.w.models.get(i.id);
    if (!model) continue;
    let entry = previous?.get(i);
    const look = looks?.[i.key];
    if (!entry || entry.model !== model || entry.unit !== ctx.unit || entry.look !== look) {
      const meshes: Mesh[] = [];
      display(model, look ? { ...i, finish:look.finish, zones:look.zones, color:look.color } : i, ctx.unit, true).traverseVisible((o) => {
        if ("isMesh" in o) {
          o.userData.tomoAsset = i.key;
          o.userData.motionProxy = model.root !== model.proxy;
          meshes.push(o as Mesh);
        }
      });
      entry = { unit: ctx.unit, model, meshes, look };
    }
    active.set(i, entry);
    for (const mesh of entry.meshes) out.push(mesh);
  }
  previous?.forEach((entry, i) => {
    if (active.get(i) !== entry) releaseOverrides(entry.meshes);
  });
  if (isolatedCache) {
    isolatedCache.clear();
    active.forEach((v, k) => isolatedCache.set(k, v));
  } else {
    projected.set(ctx.w, active);
  }
  return out;
}
