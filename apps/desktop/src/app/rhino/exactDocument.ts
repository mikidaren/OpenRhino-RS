import type { OpenRhinoProjectFile } from "../../core/projectIO";
import type { TriMeshData } from "../../types/blueprint";
import { checkExactBudget, exactEnvelope, exactReadBytes, exactShellId, MAX_EXACT_BODIES, type ExactOwner, type ExactBox } from "./prismArchive";

type Entry = {owner: ExactOwner; bytes: number};
type Origin = [number,number,number];

// This is a projection, not a second authority. Do not expose mutators or
// leak the backing Map via forEach (Object.freeze alone cannot freeze a Map).
function originIndex(owners: Iterable<Entry>): ReadonlyMap<string, Origin> {
  const map = new Map<string,Origin>();
  for (const {owner:{archive,shellId}} of owners) {
    if (archive.version === 2) map.set(shellId, archive.body.placement.origin);
  }
  const view: ReadonlyMap<string,Origin> = {
    size: map.size,
    get: id => map.get(id),
    has: id => map.has(id),
    keys: () => map.keys(),
    values: () => map.values(),
    entries: () => map.entries(),
    [Symbol.iterator]: () => map.entries(),
    forEach: (fn, self) => map.forEach((value,id) => fn.call(self,value,id,view)),
  };
  return Object.freeze(view);
}

function freezeTree(value: unknown): void {
  if (!value || typeof value !== "object" || Object.isFrozen(value)) return;
  Object.freeze(value);
  for (const child of Object.values(value)) freezeTree(child);
}

// Only accept outputs of a successful kernel operation. Files must come
// through restoreExactDocument, never through a saved mesh or a raw archive.
function own(owner: ExactOwner): Entry {
  if (exactShellId(owner.archive) !== owner.shellId || !Number.isFinite(owner.volume) ||
      owner.volume <= 0 || !owner.triangleFaceIds.length) throw Error("Invalid exact owner.");
  const bytes = exactReadBytes(owner.archive);
  const copy = structuredClone(owner);
  freezeTree(copy);
  return {owner:copy,bytes};
}

/** Persistent snapshot value. Neither rendered meshes nor selection live here. */
export class ExactDocumentRegistry {
  readonly #owners: Map<string,Entry>;
  readonly origins: ReadonlyMap<string,Origin>;

  private constructor(owners: Map<string,Entry>) {
    // Unchanged siblings share their validated archive and byte receipt.
    let bytes = 0;
    for (const entry of owners.values()) bytes += entry.bytes;
    checkExactBudget(bytes);
    this.#owners = owners;
    this.origins = originIndex(owners.values());
    Object.freeze(this);
  }

  static from(owners: readonly ExactOwner[]) {
    if (!owners.length || owners.length>MAX_EXACT_BODIES) throw Error("Invalid exact registry size.");
    const map = new Map<string,Entry>();
    let bytes = 0;
    for (const owner of owners) {
      if (map.has(owner.shellId)) throw Error("Duplicate exact shell.");
      const entry = own(owner);
      bytes += entry.bytes;
      checkExactBudget(bytes);
      map.set(owner.shellId,entry);
    }
    return new ExactDocumentRegistry(map);
  }

  get size() { return this.#owners.size; }
  get(id: string) { return this.#owners.get(id)?.owner; }
  archives(): ExactBox[] { return Array.from(this.#owners.values(), entry => entry.owner.archive); }

  withAdded(owner: ExactOwner) {
    if (this.size>=MAX_EXACT_BODIES) throw Error("Exact body limit exceeded.");
    if (this.#owners.has(owner.shellId)) throw Error("Duplicate exact shell.");
    return new ExactDocumentRegistry(new Map(this.#owners).set(owner.shellId,own(owner)));
  }

  without(ids: ReadonlySet<string>): ExactDocumentRegistry | null {
    if (!ids.size) throw Error("No exact shells selected.");
    const next = new Map(this.#owners);
    for (const id of ids) {
      if (!next.delete(id)) throw Error("Missing exact shell.");
    }
    return next.size ? new ExactDocumentRegistry(next) : null;
  }

  withReplaced(id: string, owner: ExactOwner) {
    const previous = this.get(id);
    if (!previous || id !== owner.shellId || previous.archive.version !== owner.archive.version)
      throw Error("Exact replacement must retain shell identity and version.");
    return new ExactDocumentRegistry(new Map(this.#owners).set(id,own(owner)));
  }
}

type ReadExact = (archive: ExactBox, layer: string) => Promise<{mesh: TriMeshData; owner: ExactOwner}>;

/** Read sequentially so a failed or superseded Open stops dispatching work.
 * Only expose a complete set. Never promote persisted triangles to authority. */
export async function restoreExactDocument(file: OpenRhinoProjectFile, read: ReadExact, current = () => true) {
  const records = exactEnvelope(file.exactBodies,file);
  const caches = new Map(file.meshes.map(m => [m.id,m]));
  const owners: ExactOwner[] = [];
  const meshes: TriMeshData[] = [];
  for (const archive of records) {
    if (!current()) throw Error("Superseded exact document.");
    const id = exactShellId(archive);
    const {mesh,owner} = await read(archive,caches.get(id)!.layer);
    if (!current()) throw Error("Superseded exact document.");
    if (owner.shellId !== id || owner.archive.version !== archive.version || mesh.id !== id ||
        owner.triangleFaceIds.length * 3 !== mesh.indices.length)
      throw Error("Inconsistent exact read.");
    owners.push(owner);
    meshes.push(mesh);
  }
  return {registry: ExactDocumentRegistry.from(owners),meshes};
}
