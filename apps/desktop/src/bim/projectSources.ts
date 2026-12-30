import type { SourceLint } from "./sources";

/** The bytes passed to native IFC preparation, not a regenerated export. An
 * original SHA additionally records the input before any collision rekeying. */
export type IfcProjectSource = Readonly<{
  schema: "tomo3d.ifc-source/1";
  sourceUtf8: string;
  sha256: string;
  originalSha256: string;
  rootIds: readonly string[];
  importedRevision: number;
}>;
export type CertifiedIfcSource = Readonly<{ attachment: IfcProjectSource; lint?: SourceLint }>;
const empty: readonly CertifiedIfcSource[] = Object.freeze([]);
const sources = new WeakMap<object, readonly CertifiedIfcSource[]>();
const utf8 = new TextEncoder();
const uuid = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const hash = /^[0-9a-f]{64}$/;
const fields = ["schema", "sourceUtf8", "sha256", "originalSha256", "rootIds", "importedRevision"];
const fileLimit = 32 * 1024 * 1024; // Existing native workbench IFC input limit.
const record = (v: unknown): v is Record<string, unknown> => !!v && typeof v === "object" && !Array.isArray(v);
const validRevision = (v: unknown): v is number => typeof v === "number" && Number.isSafeInteger(v) && v > 0;

export async function ifcSourceSha(bytes: Uint8Array): Promise<string> {
  const digest = await crypto.subtle.digest("SHA-256", new Uint8Array(bytes));
  return Array.from(new Uint8Array(digest), n => n.toString(16).padStart(2, "0")).join("");
}
export function importedIfcRoots(command: unknown): string[] {
  if (!record(command) || command.type !== "import_exchange_document" || !record(command.graph))
    throw Error("Missing native IFC source mapping.");
  const { objects, instances } = command.graph;
  if (!Array.isArray(objects) || !Array.isArray(instances)) throw Error("Missing native IFC root inventory.");
  const roots = [...objects, ...instances].filter(row => row?.owner?.kind === "model").map(row => row.id);
  if (!roots.length || roots.some(id => typeof id !== "string" || !uuid.test(id)) || new Set(roots).size !== roots.length)
    throw Error("Invalid native IFC root mapping.");
  return roots.sort();
}
export function projectIfcSources(owner?: object): readonly CertifiedIfcSource[] {
  return owner ? sources.get(owner) ?? empty : empty;
}
export function installIfcProjectSources(owner: object, entries: readonly CertifiedIfcSource[]) {
  if (entries.length) sources.set(owner, Object.freeze([...entries]));
}
export function appendIfcProjectSource(owner: object, entry: CertifiedIfcSource) {
  const old = projectIfcSources(owner);
  if (!old.some(row => row.attachment.sha256 === entry.attachment.sha256))
    installIfcProjectSources(owner, [...old, entry]);
}
export function encodeIfcSource(bytes: Uint8Array): string {
  const parts: string[] = [];
  for (let i = 0; i < bytes.length; i += 12 * 1024)
    parts.push(btoa(String.fromCharCode(...bytes.subarray(i, i + 12 * 1024))));
  return parts.join("");
}

/** Shape validation does not guess a mapping from display names. Native
 * preparation and a SHA check are repeated on staged cold open. */
export function decodeIfcProjectSources(raw: unknown, revision: number): readonly IfcProjectSource[] {
  if (!Array.isArray(raw) || !raw.length) throw Error("Invalid IFC project attachments.");
  const known = new Set<string>(), roots = new Set<string>();
  return Object.freeze(raw.map((entry: unknown) => {
    const rootIds = record(entry) && Array.isArray(entry.rootIds) ? entry.rootIds : [];
    if (!record(entry) || Object.keys(entry).length !== fields.length || fields.some(k => !Object.prototype.hasOwnProperty.call(entry,k)) ||
      entry.schema !== "tomo3d.ifc-source/1" || typeof entry.sourceUtf8 !== "string" || !entry.sourceUtf8.length ||
      entry.sourceUtf8.length > fileLimit || utf8.encode(entry.sourceUtf8).length > fileLimit ||
      typeof entry.sha256 !== "string" || !hash.test(entry.sha256) || known.has(entry.sha256) ||
      typeof entry.originalSha256 !== "string" || !hash.test(entry.originalSha256) ||
      !validRevision(entry.importedRevision) || entry.importedRevision > revision ||
      !rootIds.length || rootIds.some((id,i) =>
        typeof id !== "string" || !uuid.test(id) || (i>0 && id <= rootIds[i-1]) || roots.has(id)))
      throw Error("Invalid or duplicate IFC source attachment/mapping.");
    known.add(entry.sha256);
    for (const id of rootIds) roots.add(id);
    return Object.freeze({schema:entry.schema, sourceUtf8:entry.sourceUtf8, sha256:entry.sha256,
      originalSha256:entry.originalSha256, importedRevision:entry.importedRevision, rootIds:Object.freeze([...rootIds])});
  }));
}

export async function verifyIfcProjectSources(
  attachments: readonly IfcProjectSource[], port: (request: string)=>Promise<string>,
  lease: {documentId:string;revision:number}, current:()=>boolean,
): Promise<readonly CertifiedIfcSource[]> {
  const validated: CertifiedIfcSource[] = [];
  for (const attachment of attachments) {
    const bytes = utf8.encode(attachment.sourceUtf8);
    if (!current() || await ifcSourceSha(bytes) !== attachment.sha256 || !current())
      throw Error("IFC source changed or project open was superseded.");
    // The existing native read-only admission is the source authority. Never
    // dispatch its prepared import command into the restored document.
    const reply: unknown = JSON.parse(await port(JSON.stringify({protocolVersion:2,op:"export_exact",documentId:lease.documentId,
      expectedRevision:lease.revision, export:{format:"prepare_import",sourceFormat:"ifc",bytesBase64:encodeIfcSource(bytes)}})));
    if (!current() || !record(reply) || !reply.ok || reply.protocolVersion !== 2 || reply.documentId !== lease.documentId ||
      reply.revision !== lease.revision || !record(reply.result) || reply.result.op !== "export_exact" || reply.result.format !== "prepare_import" ||
      JSON.stringify(importedIfcRoots(reply.result.command)) !== JSON.stringify(attachment.rootIds))
      throw Error("IFC source could not be verified against its native mapping.");
    validated.push(Object.freeze({attachment,lint:reply.result.lint as SourceLint | undefined}));
  }
  return Object.freeze(validated);
}
