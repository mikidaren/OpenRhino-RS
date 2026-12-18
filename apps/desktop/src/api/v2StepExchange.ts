/**
 * STEP is exchanged with the current Rust KernelSessionV2, not with a detached
 * serializer or the legacy faceted STEP commands. The caller supplies the same
 * serialized transport/lease used by the other v2 commands.
 */
const STEP_FILE_MAX_BYTES = 32 * 1024 * 1024;
const CONTROL = /[\u0000-\u001f\u007f-\u009f]/;
const STEP_HEADER = "ISO-10303-21;";

export type V2StepLease = Readonly<{
  documentId: string;
  generation: number;
  expectedRevision: number;
}>;

export type V2StepFile = Pick<File, "name" | "size" | "arrayBuffer">;
export type V2StepSchema = "ap214" | "ap242";
export type V2StepSelection = Readonly<{ kind: "body" | "mesh" | "curve"; id: string }>;
export type V2StepTransport = Readonly<{
  dispatchRaw: (request: string) => Promise<string>;
  /** Check document incarnation and lease ownership, not the changing Rust revision. */
  isCurrent: (lease: V2StepLease) => boolean;
  maxBytes?: number;
}>;

type V2StepCommand =
  | Readonly<{ type: "import_step"; text: string }>
  | Readonly<{ type: "export_step"; entity: string; schema: V2StepSchema }>;

export class V2StepExchangeError extends Error {
  constructor(readonly code: string, message: string) {
    super(message);
    this.name = "V2StepExchangeError";
  }
}

type Row = Record<string, unknown>;
function row(value: unknown): value is Row {
  return typeof value === "object" && value !== null && !Array.isArray(value);
}
function exact(row: Row, keys: readonly string[]) {
  return Object.keys(row).length === keys.length &&
    keys.every(key => Object.prototype.hasOwnProperty.call(row, key));
}
function revision(value: unknown): value is number {
  return typeof value === "number" && Number.isSafeInteger(value) && value >= 0;
}
function id(value: unknown): value is string {
  return typeof value === "string" && value.trim().length > 0 && !CONTROL.test(value);
}
function invalidReply(): never {
  throw new V2StepExchangeError("invalidReply", "Invalid exact STEP reply from the Rust session.");
}
function requireCurrent(lease: V2StepLease, transport: V2StepTransport) {
  if (!id(lease.documentId) || !revision(lease.generation) || !revision(lease.expectedRevision)) {
    throw new V2StepExchangeError("invalidLease", "STEP requires a valid Rust session lease.");
  }
  if (!transport.isCurrent(lease)) {
    throw new V2StepExchangeError("staleLease", "The STEP command no longer owns the current document.");
  }
}

async function execute(lease: V2StepLease, transport: V2StepTransport, command: V2StepCommand) {
  requireCurrent(lease, transport);
  const raw = await transport.dispatchRaw(JSON.stringify({
    protocolVersion: 2,
    op: "execute",
    documentId: lease.documentId,
    expectedRevision: lease.expectedRevision,
    command,
  }));
  // A request may already have been committed in its original Rust session.
  // Do not retry, issue an undo, or report an old receipt to a new document.
  requireCurrent(lease, transport);
  let envelope: unknown;
  try { envelope = JSON.parse(raw); } catch { invalidReply(); }
  if (!row(envelope) || envelope.protocolVersion !== 2 ||
      ("documentId" in envelope && envelope.documentId !== lease.documentId)) {
    invalidReply();
  }
  if (envelope.ok === false) {
    const keys = ["protocolVersion", "ok", "error"];
    if ("documentId" in envelope) keys.push("documentId");
    if ("revision" in envelope) keys.push("revision");
    if (!exact(envelope, keys) ||
        ("revision" in envelope && (!("documentId" in envelope) || !revision(envelope.revision))) ||
        !row(envelope.error) || !exact(envelope.error, ["code", "message"]) ||
        !id(envelope.error.code) || typeof envelope.error.message !== "string" ||
        !envelope.error.message.trim()) {
      invalidReply();
    }
    throw new V2StepExchangeError(envelope.error.code, envelope.error.message);
  }
  if (envelope.ok !== true ||
      !exact(envelope, ["protocolVersion", "ok", "documentId", "revision", "result"]) ||
      !revision(envelope.revision) || !row(envelope.result) ||
      !exact(envelope.result, ["op", "reply"]) || envelope.result.op !== "execute") {
    invalidReply();
  }
  const reply = envelope.result.reply;
  if (!row(reply) || !exact(reply, ["base_revision", "revision", "output"]) ||
      reply.base_revision !== lease.expectedRevision || reply.revision !== envelope.revision ||
      !row(reply.output)) {
    invalidReply();
  }
  return { revision: envelope.revision, output: reply.output };
}

export async function importV2Step(file: V2StepFile, lease: V2StepLease, transport: V2StepTransport) {
  requireCurrent(lease, transport);
  if (!/\.(step|stp)$/i.test(file.name)) {
    throw new V2StepExchangeError("invalidFileType", "Choose a .step or .stp file.");
  }
  const requested = transport.maxBytes ?? STEP_FILE_MAX_BYTES;
  if (!revision(requested) || requested === 0) {
    throw new V2StepExchangeError("invalidFileLimit", "Invalid STEP file byte limit.");
  }
  const limit = Math.min(requested, STEP_FILE_MAX_BYTES);
  if (!revision(file.size) || file.size === 0 || file.size > limit) {
    throw new V2StepExchangeError("invalidFileSize", "STEP file is empty or exceeds the byte limit.");
  }
  const bytes = await file.arrayBuffer();
  requireCurrent(lease, transport);
  if (bytes.byteLength !== file.size || bytes.byteLength > limit) {
    throw new V2StepExchangeError("invalidFileSize", "STEP file byte length changed or exceeds the byte limit.");
  }
  let text: string;
  try { text = new TextDecoder("utf-8", { fatal: true }).decode(bytes); }
  catch { throw new V2StepExchangeError("invalidUtf8", "STEP file is not valid UTF-8 text."); }
  const result = await execute(lease, transport, { type: "import_step", text });
  const { output } = result;
  const change = output.change;
  if (result.revision !== lease.expectedRevision + 1 || output.kind !== "edited" ||
      !exact(output, ["kind", "change"]) || !row(change) ||
      !exact(change, ["upserted", "removed", "topology"]) ||
      !Array.isArray(change.upserted) || change.upserted.length !== 1 || !id(change.upserted[0]) ||
      !Array.isArray(change.removed) || change.removed.length !== 0 || !row(change.topology)) {
    invalidReply();
  }
  return { revision: result.revision, insertedBodyId: change.upserted[0] };
}

function stepDownloadName(entity: string) {
  let name = (entity.split(/[\\/]/).pop() ?? "").trim()
    .replace(/[\u0000-\u001f\u007f-\u009f<>:"|?*]/g, "_")
    .slice(0, 120).replace(/[. ]+$/, "");
  if (!name) name = "tomo3d_body";
  if (/^(con|prn|aux|nul|com[1-9]|lpt[1-9])(?:\.|$)/i.test(name)) name = `_${name}`;
  return /\.(step|stp)$/i.test(name) ? name : `${name}.step`;
}

export async function exportV2Step(
  selection: readonly V2StepSelection[],
  schema: V2StepSchema,
  lease: V2StepLease,
  transport: V2StepTransport & { save: (filename: string, text: string) => void | Promise<void> },
) {
  requireCurrent(lease, transport);
  const entity = selection.length === 1 ? selection[0] : undefined;
  if (entity?.kind !== "body" || !id(entity.id)) {
    throw new V2StepExchangeError("selectionRequired", "Select exactly one canonical B-Rep body to export STEP.");
  }
  if (schema !== "ap214" && schema !== "ap242") {
    throw new V2StepExchangeError("invalidSchema", "Choose AP214 or AP242.");
  }
  const result = await execute(lease, transport, { type: "export_step", entity: entity.id, schema });
  const { output } = result;
  if (result.revision !== lease.expectedRevision || output.kind !== "step" ||
      !exact(output, ["kind", "text"]) || typeof output.text !== "string" || !output.text.startsWith(STEP_HEADER)) {
    invalidReply();
  }
  requireCurrent(lease, transport);
  const filename = stepDownloadName(entity.id);
  await transport.save(filename, output.text);
  return { filename, revision: result.revision };
}
