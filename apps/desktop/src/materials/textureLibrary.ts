import type { TextureSource } from "./localTexture";
import type { Instance } from "../tomoAsset/archive";

export type LibraryTexture = TextureSource & {
  id: string;
  width: number;
  height: number;
  thumb: string;
  companion?: boolean;
  pbr?: { detail: TextureSource; width: number; height: number; masked: boolean };
};

// The local library belongs to this device. Embedded copies live only
// for the current project, even when a matching local file is removed.
export class TextureLibrary {
  private local = new Map<string, LibraryTexture>();
  private embedded = new Map<string, LibraryTexture>();
  private current = new Map<string, LibraryTexture>();
  private listeners = new Set<() => void>();

  subscribe = (notify: () => void) => {
    this.listeners.add(notify);
    return () => {
      this.listeners.delete(notify);
    };
  };
  snapshot = (): ReadonlyMap<string, LibraryTexture> => this.current;
  private publish() {
    this.current = new Map([...this.local, ...this.embedded]);
    this.listeners.forEach((notify) => notify());
  }

  restore(images: readonly LibraryTexture[]) {
    this.embedded = new Map(images.map((image) => [image.id, image]));
    this.publish();
  }

  updatePreview(image: LibraryTexture, preview: Pick<LibraryTexture, "width" | "height" | "thumb">) {
    if (this.embedded.get(image.id) !== image) return;
    this.embedded.set(image.id, { ...image, ...preview, id: image.id });
    this.publish();
  }

  isLocal(id: string) {
    return this.local.has(id);
  }

  private version = 0;
  private openCount = 0;
  private localEdits = new Map<string, { version: number; image: LibraryTexture | null }>();

  async open() {
    const started = this.version;
    this.openCount += 1;
    try {
      const images = await transact("readonly", (store) => store.getAll());
      const next = new Map(images.map((image: LibraryTexture) => [image.id, image]));
      for (const [id, edit] of this.localEdits) {
        if (edit.version <= started) continue;
        if (edit.image) next.set(id, edit.image);
        else next.delete(id);
      }
      this.local = next;
      this.publish();
    } finally {
      this.openCount -= 1;
      if (this.openCount === 0) this.localEdits.clear();
    }
  }

  async add(images: readonly LibraryTexture[]) {
    const additions = new Map<string, LibraryTexture>();
    for (const image of images) {
      if (!this.local.has(image.id) && !additions.has(image.id)) additions.set(image.id, image);
    }
    if (!additions.size) return;
    await transact("readwrite", (store) => {
      for (const image of additions.values()) store.put(image);
    });
    const version = ++this.version;
    additions.forEach((image, id) => {
      this.local.set(id, image);
      if (this.openCount > 0) this.localEdits.set(id, { version, image });
    });
    this.publish();
  }

  async remove(id: string) {
    await transact("readwrite", (store) => {
      store.delete(id);
    });
    const version = ++this.version;
    this.local.delete(id);
    if (this.openCount > 0) this.localEdits.set(id, { version, image: null });
    this.publish();
  }

  used(
    materials: readonly { render_material_id?: string | null }[],
    instances: readonly Pick<Instance, "finish" | "zones">[],
  ) {
    const used = new Set<LibraryTexture>();
    const include = (id?: string | null) => {
      const image = id && this.current.get(id);
      if (image) used.add(image);
    };
    for (const material of materials) include(material.render_material_id);
    for (const instance of instances) {
      include(instance.finish);
      for (const zone of Object.values(instance.zones ?? {})) include(zone);
    }
    return [...used];
  }
}

function transact(
  mode: "readonly",
  run: (store: IDBObjectStore) => IDBRequest<LibraryTexture[]>,
): Promise<LibraryTexture[]>;
function transact(mode: "readwrite", run: (store: IDBObjectStore) => void): Promise<void>;
function transact(mode: IDBTransactionMode, run: (store: IDBObjectStore) => IDBRequest<LibraryTexture[]> | void) {
  return new Promise<LibraryTexture[] | void>((resolve, reject) => {
    const request = indexedDB.open("tomo-finish-textures", 1);
    request.onupgradeneeded = () => request.result.createObjectStore("images", { keyPath: "id" });
    request.onerror = () => reject(request.error);
    request.onsuccess = () => {
      const db = request.result;
      const tx = db.transaction("images", mode);
      const result = run(tx.objectStore("images"));
      tx.oncomplete = () => { db.close(); resolve(result?.result); };
      tx.onabort = () => { db.close(); reject(tx.error); };
      tx.onerror = () => { db.close(); reject(tx.error); };
    };
  });
}

export const textureLibrary = new TextureLibrary();
