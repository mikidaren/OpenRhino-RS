import { canonicalEnvelope, graphId, mixedCanonicalEnvelope, readBytes, type DocumentOwner as ExactOwner, type DocumentRecord, type GraphRecord } from "./canonicalArchive";
import {
  CANONICAL_PROJECT_SCHEMA_VERSION, MIXED_CANONICAL_PROJECT_SCHEMA_VERSION, REFERENCED_CANONICAL_PROJECT_SCHEMA_VERSION,
} from "../../core/canonicalProjectSchema";
import type { Tomo3DProjectFile } from "../../core/projectIO";
import type { TriMeshData } from "../../types/blueprint";
import { checkExactBudget, exactEnvelope, exactReadBytes, exactShellId, MAX_EXACT_BODIES, type ExactBox } from "./canonicalArchive";

type Entry = {owner: ExactOwner; bytes: number; origin?: Origin};
type Origin = [number,number,number];

// This is a projection, not a second authority. Do not expose mutators or
// leak the backing Map via forEach (Object.freeze alone cannot freeze a Map).
function originIndex(owners: Iterable<Entry>): ReadonlyMap<string, Origin> {
  const map = new Map<string,Origin>();
  for (const {owner,origin} of owners) {
    if(origin) map.set(owner.shellId,origin);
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
  if (!value || typeof value !== "object") return;
  Object.freeze(value);
  for (const child of Object.values(value)) freezeTree(child);
}

// Only accept outputs of a successful kernel operation. Files must come
// through restoreExactDocument, never through a saved mesh or a raw archive.
function own(owner: ExactOwner, transfer?:"workerAck"): Entry {
  const record=owner.archive;
  const id=record.version==="canonical" ? graphId(record.body) : exactShellId(record);
  if (id !== owner.shellId || !Number.isFinite(owner.volume) ||
      owner.volume <= 0 || !owner.triangleFaceIds.length) throw Error("Invalid exact owner.");
  const bytes = record.version==="canonical" ? readBytes(record.body) : exactReadBytes(record);
  // A fresh structured-cloned Worker receipt can transfer its graph once.
  // Keep identity for the lease handshake; never borrow a file or UI object.
  const copy = transfer==="workerAck" && record.version==="canonical"
    ? {...owner,archive:{...record},triangleFaceIds:[...owner.triangleFaceIds]}
    : structuredClone(owner);
  freezeTree(copy);
  // Stable per-entry identity keeps an untouched neighbour's GPU anchor
  // valid across registry commits. Replacing this entry always recomputes it.
  const archive=copy.archive;
  if(archive.version==="canonical"){
    const {x,y,z}=archive.body.placement.origin;
    return {owner:copy,bytes,origin:Object.freeze([x,y,z] as Origin) as Origin};
  }
  return {owner:copy,bytes,origin:archive.version===2 ? archive.body.placement.origin : undefined};
}

export type ExactDocumentScope = "exclusive" | "mixed";

/** Persistent snapshot value. Neither rendered meshes nor selection live here. */
export class ExactDocumentRegistry {
  readonly #owners: Map<string,Entry>;
  readonly origins: ReadonlyMap<string,Origin>;

  private constructor(owners: Map<string,Entry>, readonly scope:ExactDocumentScope) {
    // Unchanged siblings share their validated archive and byte receipt.
    let bytes = 0;
    const canonical=owners.values().next().value?.owner.archive.version==="canonical";
    if (scope==="mixed" && !canonical) throw Error("Mixed documents require canonical owners.");
    for (const entry of owners.values()) {
      if ((entry.owner.archive.version==="canonical")!==canonical) throw Error("Mixed exact authorities.");
      bytes+=entry.bytes;
    }
    checkExactBudget(bytes);
    this.#owners = owners;
    this.origins = originIndex(owners.values());
    Object.freeze(this);
  }

  static from(owners: readonly ExactOwner[]) {
    return ExactDocumentRegistry.create(owners,"exclusive");
  }

  static fromMixed(owners: readonly ExactOwner[]) {
    return ExactDocumentRegistry.create(owners,"mixed");
  }

  private static create(owners: readonly ExactOwner[], scope:ExactDocumentScope) {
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
    return new ExactDocumentRegistry(map,scope);
  }

  get size() { return this.#owners.size; }
  get(id: string) { return this.#owners.get(id)?.owner; }
  archives() {
    return Array.from(this.#owners.values(), entry => {
      const record=entry.owner.archive;
      if (record.version==="canonical") throw Error("Cannot downgrade canonical bodies.");
      return record;
    });
  }
  projectBodies() {
    const graphs=[];
    for (const {owner:{archive}} of this.#owners.values()) {
      if (archive.version!=="canonical") return {exactBodies:this.archives()};
      graphs.push(archive.body);
    }
    return this.scope==="mixed"
      ? {canonicalBodies:graphs,canonicalDisplayIds:[...this.#owners.keys()]}
      : {canonicalBodies:graphs};
  }

  withAdded(owner: ExactOwner) {
    if (this.size>=MAX_EXACT_BODIES) throw Error("Exact body limit exceeded.");
    if (this.#owners.has(owner.shellId)) throw Error("Duplicate exact shell.");
    return new ExactDocumentRegistry(new Map(this.#owners).set(owner.shellId,own(owner)),this.scope);
  }

  without(ids: ReadonlySet<string>): ExactDocumentRegistry | null {
    if (!ids.size) throw Error("No exact shells selected.");
    const next = new Map(this.#owners);
    for (const id of ids) {
      if (!next.delete(id)) throw Error("Missing exact shell.");
    }
    return next.size ? new ExactDocumentRegistry(next,this.scope) : null;
  }

  /** Replace in registry order without re-owning or re-anchoring siblings. */
  withSplit(id:string,lower:ExactOwner,upper:ExactOwner) {
    if(this.size>=MAX_EXACT_BODIES || this.get(id)?.archive.version!=="canonical" ||
        lower.shellId===upper.shellId || [lower,upper].some(o=>
          o.archive.version!=="canonical" || !o.shellId || this.#owners.has(o.shellId)))
      throw Error("Invalid exact split identities or body count.");
    const next=new Map<string,Entry>();
    for(const [key,entry] of this.#owners) {
      if(key!==id) next.set(key,entry);
      else for(const {archive,shellId,volume,triangleFaceIds} of [lower,upper])
        next.set(shellId,own({archive,shellId,volume,triangleFaceIds}));
    }
    return new ExactDocumentRegistry(next,this.scope);
  }

  withReplaced(id: string, owner: ExactOwner, transfer?:"workerAck") {
    const previous = this.get(id);
    if (!previous || id !== owner.shellId || previous.archive.version !== owner.archive.version)
      throw Error("Exact replacement must retain shell identity and version.");
    return new ExactDocumentRegistry(new Map(this.#owners).set(id,own(owner,transfer)),this.scope);
  }
}

type ReadExact<T extends DocumentRecord> = (archive: T, layer: string) => Promise<{mesh: TriMeshData; owner: ExactOwner}>;

/** Read sequentially so a failed or superseded Open stops dispatching work.
 * Only expose a complete set. Never promote persisted triangles to authority. */
export async function restoreExactDocument(file: Tomo3DProjectFile, read: ReadExact<ExactBox>, current = () => true) {
  return restoreBatch(file,exactEnvelope(file.exactBodies,file),read,current,false);
}

export function usesCanonicalProjectArchive(file:Tomo3DProjectFile) {
  return file.schemaVersion===CANONICAL_PROJECT_SCHEMA_VERSION ||
    file.schemaVersion===REFERENCED_CANONICAL_PROJECT_SCHEMA_VERSION ||
    file.schemaVersion===MIXED_CANONICAL_PROJECT_SCHEMA_VERSION;
}

export function restoreCanonicalDocument(file:Tomo3DProjectFile,read:ReadExact<DocumentRecord>,current:()=>boolean) {
  const mixed=file.schemaVersion===MIXED_CANONICAL_PROJECT_SCHEMA_VERSION;
  const graphs=mixed
    ? mixedCanonicalEnvelope(file.canonicalBodies,file.canonicalDisplayIds,file).canonicalBodies
    : usesCanonicalProjectArchive(file)
      ? canonicalEnvelope(file.canonicalBodies,{...file,schemaVersion:CANONICAL_PROJECT_SCHEMA_VERSION})
      : undefined;
  const records:DocumentRecord[]=graphs?.map((body):GraphRecord=>({version:"canonical",body}))
    ?? exactEnvelope(file.exactBodies,file);
  return restoreBatch(file,records,read,current,true,mixed);
}

async function restoreBatch<T extends DocumentRecord>(file:Tomo3DProjectFile,records:T[],read:ReadExact<T>,
    current:()=>boolean,canonical:boolean,mixed=false) {
  const caches = new Map(file.meshes.map(m => [m.id,m]));
  const owners: ExactOwner[] = [];
  const meshes: TriMeshData[] = [];
  for (const archive of records) {
    if (!current()) throw Error("Superseded exact document.");
    const id = archive.version==="canonical" ? graphId(archive.body) : exactShellId(archive);
    const {mesh,owner} = await read(archive,caches.get(id)!.layer);
    if (!current()) throw Error("Superseded exact document.");
    if (owner.shellId !== id || owner.archive.version !== (canonical ? "canonical" : archive.version) || mesh.id !== id ||
        owner.triangleFaceIds.length * 3 !== mesh.indices.length)
      throw Error("Inconsistent exact read.");
    owners.push(owner);
    meshes.push(mesh);
  }
  if (mixed) {
    const authoritative=new Map(meshes.map(mesh=>[mesh.id,mesh]));
    return {registry:ExactDocumentRegistry.fromMixed(owners),
      meshes:file.meshes.map(mesh=>authoritative.get(mesh.id) ?? mesh)};
  }
  return {registry:ExactDocumentRegistry.from(owners),meshes};
}
