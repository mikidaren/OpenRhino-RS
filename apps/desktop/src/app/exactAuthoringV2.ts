import type { KernelSessionV2TransportReceipt } from "../api/kernelSessionV2";

export type ExactAuthoringLeaseV2 = Readonly<{ documentId: string; revision: number }>;
type Phase = "new" | "ready" | "closed" | "pending" | "quarantined";
type Operation = "open" | "read" | "execute" | "extrude_profile" | "close";
type Write = "none" | "unknown" | "committed";
export type ExactStepSchemaV2 = "ap214" | "ap242";
type Outcome =
  | { kind: "published" | "unchanged" | "closed"; revision: number }
  | { kind: "rejected"; code: string }
  | { kind: "quarantined"; write: Write; revision: number };
type Reply =
  | { ok: true; revision: number; data: unknown }
  | { ok: false; code: string; uncertain: boolean };

export type StagedExactAuthoringCandidateV2<T> = ExactAuthoringLeaseV2 & Readonly<{
  projection: T;
  current(): boolean;
  retire(): Promise<void>;
}>;
type PrepareCheckpointV2<W> = (
  lease: ExactAuthoringLeaseV2, current: () => boolean, send: (request: string) => Promise<string>,
) => Promise<W>;

export interface ExactAuthoringPortsV2<T> {
  documentId: string;
  chordTolerance: number;
  client: { send(input: string, signal?: AbortSignal): Promise<KernelSessionV2TransportReceipt> };
  project(fullCommittedRead: unknown, current: ExactAuthoringLeaseV2): T | undefined;
  publish(projection: T, current: ExactAuthoringLeaseV2): boolean;
  leaseOwner?: {
    current(): ExactAuthoringLeaseV2 | undefined | null;
    holdAuthoring(): boolean;
    releaseAuthoring(): void;
  };
}
const rejected = (code: string): Outcome => ({kind:"rejected",code});
const invalid = {ok:false,code:"invalidReply",uncertain:true} as const;
const mutates = (op: Operation) => op === "execute" || op === "extrude_profile";
const lost = (r: Extract<Reply,{ok:false}>) =>
  r.uncertain || ["documentQuarantined","documentNotOpen","staleRevision","documentAlreadyOpen"].includes(r.code);

export function createExactAuthoringV2<T>({ documentId, chordTolerance, client, project, publish, leaseOwner }: ExactAuthoringPortsV2<T>) {
  let phase: Phase = "new";
  let revision = 0;
  let held = false;
  let operation = 0;
  const begin = () => { phase = "pending"; return ++operation; };
  const lease = (): ExactAuthoringLeaseV2 => Object.freeze({documentId,revision});
  const matches = (expected: ExactAuthoringLeaseV2 | undefined | null) =>
    expected?.documentId === documentId && expected.revision === revision;
  const bindingMatches = () => !leaseOwner || matches(leaseOwner.current());
  function hold(): boolean {
    if (held || !leaseOwner) return true;
    if (!leaseOwner.holdAuthoring()) return false;
    held = true;
    return true;
  }
  function settle(next: Phase) {
    if (held && leaseOwner) { leaseOwner.releaseAuthoring(); held = false; }
    phase = next;
  }
  function quarantine(write: Write): Outcome {
    hold();
    phase = "quarantined";
    return {kind:"quarantined",write,revision};
  }
  async function request(
    op: Operation, signal?: AbortSignal, payload?: {command:unknown} | {profile:unknown},
  ): Promise<Reply> {
    let input: string;
    try {
      input = JSON.stringify({
        protocolVersion:2,documentId,op,
        ...(op === "open" ? {} : {expectedRevision:revision}),
        ...(op === "read" ? {chordTolerance} : {}),
        ...payload,
      });
    } catch { return {ok:false,code:"invalidRequest",uncertain:false}; }
    try {
      const r = await client.send(input,signal);
      if (r.kind === "transportError") return {ok:false,code:r.code,uncertain:r.uncertain};
      const data = JSON.parse(r.output);
      if (data.protocolVersion !== 2 || (data.documentId !== undefined && data.documentId !== documentId))
        return invalid;
      if (data.ok === false && typeof data.error?.code === "string") {
        const uncertain = data.revision !== undefined && data.revision !== revision;
        return {ok:false,code:data.error.code,uncertain};
      }
      const rev = data.revision;
      if (data.ok !== true || data.result?.op !== op || data.documentId !== documentId ||
          !Number.isSafeInteger(rev) || !(rev === revision || (mutates(op) && rev === revision + 1)) ||
          (mutates(op) && (data.result.reply?.revision !== rev || data.result.reply?.base_revision !== revision)))
        return invalid;
      return {ok:true,revision:rev,data};
    } catch { return invalid; }
  }
  async function readAndPublish(write: Write, signal?: AbortSignal): Promise<Outcome> {
    const r = await request("read",signal);
    if (!r.ok) return quarantine(write);
    try {
      const current = lease(), projection = project(r.data,current);
      if (projection === undefined || !publish(projection,current)) return quarantine(write);
    } catch { return quarantine(write); }
    settle("ready");
    return {kind:"published",revision};
  }
  const canSave = () => phase === "ready" && bindingMatches();
  const canOpenAnother = () => phase === "new" || phase === "closed" || canSave();
  const readyError = (expected: ExactAuthoringLeaseV2): string | undefined =>
    phase !== "ready" ? phase === "pending" ? "busy" : phase :
      !matches(expected) || !bindingMatches() ? "staleRevision" : undefined;
  async function open(signal?: AbortSignal): Promise<Outcome> {
    if (phase !== "new") return rejected(phase === "pending" ? "busy" : "alreadyUsed");
    if (!documentId.trim() || !Number.isFinite(chordTolerance) || chordTolerance <= 0)
      return rejected("invalidRequest");
    begin();
    const r = await request("open",signal);
    if (r.ok) return readAndPublish("none",signal);
    if (lost(r)) return quarantine("none");
    settle("new");
    return rejected(r.code);
  }
  async function refresh(expected: ExactAuthoringLeaseV2, signal?: AbortSignal): Promise<Outcome> {
    const error = readyError(expected);
    if (error) return rejected(error);
    if (signal?.aborted) return rejected("cancelled");
    begin();
    const r = await request("read",signal);
    if (!r.ok) {
      if (lost(r)) return quarantine("none");
      settle("ready");
      return rejected(r.code);
    }
    try {
      if (project(r.data,lease()) === undefined || !bindingMatches()) return quarantine("none");
    } catch { return quarantine("none"); }
    // This Store already owns the committed revision; it admits only advances.
    settle("ready");
    return {kind:"unchanged",revision};
  }
  async function dispatchWrite(
    expected: ExactAuthoringLeaseV2, op: "execute" | "extrude_profile", value: unknown, signal?: AbortSignal,
  ): Promise<Outcome> {
    const error = readyError(expected);
    if (error) return rejected(error);
    if (!value || typeof value !== "object" || Array.isArray(value)) return rejected("invalidRequest");
    if (signal?.aborted) return rejected("cancelled");
    if (!hold()) return rejected("busy");
    begin();
    const r = await request(op,signal,op === "execute" ? {command:value} : {profile:value});
    if (!r.ok) {
      if (lost(r)) return quarantine("unknown");
      settle("ready");
      return rejected(r.code);
    }
    if (r.revision === revision) {
      if (!bindingMatches()) return quarantine("none");
      settle("ready");
      return {kind:"unchanged",revision};
    }
    revision = r.revision;
    // No projection means we cannot publish or pretend Rust rolled back.
    return readAndPublish("committed",signal);
  }
  const execute = (expected: ExactAuthoringLeaseV2, command: unknown, signal?: AbortSignal) =>
    dispatchWrite(expected,"execute",command,signal);
  const extrudeProfile = (expected: ExactAuthoringLeaseV2, profile: unknown, signal?: AbortSignal) =>
    dispatchWrite(expected,"extrude_profile",profile,signal);

  /** Open is staged by project IO against this controller's fresh incarnation.
   * Adoption synchronously accepts the validated projection AND metadata, or
   * returns false without writing either. Never stage twice or retire an adopted body. */
  async function stageOpen<C extends StagedExactAuthoringCandidateV2<T>>(
    loadDetached: () => Promise<C>, adopt: (candidate: C, lease: ExactAuthoringLeaseV2) => boolean,
  ): Promise<Outcome> {
    if (phase !== "new") return rejected(phase === "pending" ? "busy" : "alreadyUsed");
    begin();
    let candidate: C;
    try { candidate = await loadDetached(); }
    catch { settle("closed"); return rejected("stageOpenFailed"); }
    if (candidate.documentId !== documentId || !Number.isSafeInteger(candidate.revision) || candidate.revision < 0) {
      settle("closed");
      return rejected("invalidStagedLease");
    }
    async function retire(code: string): Promise<Outcome> {
      try { await candidate.retire(); } catch { /* Detached only; never retry an uncertain close. */ }
      settle("closed");
      return rejected(code);
    }
    let current = false;
    try { current = candidate.current(); } catch { /* Superseded. */ }
    if (!current) return retire("staleStage");
    const next = Object.freeze({documentId,revision:candidate.revision});
    try {
      if (!adopt(candidate,next)) return retire("stageRejected");
    } catch {
      // Adoption could already have published before an unexpected throw.
      // Do not close an incarnation that could now be the live document.
      revision = next.revision;
      return quarantine("none");
    }
    revision = next.revision;
    settle("ready");
    return {kind:"published",revision};
  }

  /** The IO owner captures/validates metadata and returns a deferred download.
   * The supplied port can send exactly one checkpoint at this owned revision. */
  async function checkpoint<W>(
    expected: ExactAuthoringLeaseV2, prepare: PrepareCheckpointV2<W>, signal?: AbortSignal,
  ): Promise<Outcome | {kind:"checkpoint";revision:number;prepared:W}> {
    const error = readyError(expected);
    if (error) return rejected(error);
    if (signal?.aborted) return rejected("cancelled");
    const token = begin(), pinned = lease();
    let requested = false, acknowledged = false, uncertain = false;
    const current = () => !signal?.aborted && token === operation && matches(pinned) && bindingMatches() &&
      (phase === "ready" || phase === "pending");
    const port = async (input: string) => {
      const q = JSON.parse(input);
      if (!current() || phase !== "pending" || requested || q.protocolVersion !== 2 ||
          q.op !== "checkpoint" || q.documentId !== pinned.documentId || q.expectedRevision !== pinned.revision)
        throw Error("Invalid exact checkpoint request.");
      requested = true;
      let r: KernelSessionV2TransportReceipt;
      try { r = await client.send(input,signal); }
      catch (e) { uncertain = true; throw e; }
      if (r.kind === "transportError") {
        uncertain = r.uncertain || ["documentQuarantined","documentNotOpen","staleRevision"].includes(r.code);
        throw Error(r.code);
      }
      try {
        const data = JSON.parse(r.output);
        if (data.protocolVersion !== 2 ||
            (data.documentId !== undefined && data.documentId !== pinned.documentId)) throw Error("invalidReply");
        if (data.ok === false && typeof data.error?.code === "string") {
          uncertain = ["documentQuarantined","documentNotOpen","staleRevision"].includes(data.error.code) ||
            (data.revision !== undefined && data.revision !== pinned.revision);
          return r.output;
        }
        if (data.ok !== true || data.documentId !== pinned.documentId || data.revision !== pinned.revision ||
            data.result?.op !== "checkpoint" || typeof data.result.archive !== "string" || !data.result.archive.length)
          throw Error("invalidReply");
        acknowledged = true;
        return r.output;
      } catch (e) { uncertain = true; throw e; }
    };
    try {
      const prepared = await prepare(pinned,current,port);
      if (uncertain || !bindingMatches()) return quarantine("none");
      if (!acknowledged || !current()) { settle("ready"); return rejected("checkpointRejected"); }
      settle("ready");
      return {kind:"checkpoint",revision,prepared};
    } catch {
      if (uncertain || !bindingMatches()) return quarantine("none");
      settle("ready");
      return rejected("checkpointRejected");
    }
  }
  async function queryStep(
    expected: ExactAuthoringLeaseV2, entity: string, schema: ExactStepSchemaV2 = "ap242", signal?: AbortSignal,
  ): Promise<Outcome | {kind:"step";revision:number;text:string}> {
    const error = readyError(expected);
    if (error) return rejected(error);
    if (!entity.trim() || (schema !== "ap214" && schema !== "ap242")) return rejected("invalidRequest");
    if (signal?.aborted) return rejected("cancelled");
    begin();
    const r = await request("execute",signal,{command:{type:"export_step",entity,schema}});
    if (!r.ok) {
      if (lost(r)) return quarantine("none");
      settle("ready");
      return rejected(r.code);
    }
    if (r.revision !== revision) {
      revision = r.revision;
      return quarantine("committed");
    }
    if (!bindingMatches()) return quarantine("none");
    const output = (r.data as {result:{reply:{output?:{kind?:unknown;text?:unknown}}}}).result.reply.output;
    settle("ready");
    if (output?.kind !== "step" || typeof output.text !== "string" ||
        !output.text.startsWith("ISO-10303-21;") || !output.text.trimEnd().endsWith("END-ISO-10303-21;"))
      return rejected("invalidStepReply");
    return {kind:"step",revision,text:output.text};
  }
  async function close(signal?: AbortSignal): Promise<Outcome> {
    const error = readyError(lease());
    if (error) return rejected(error);
    begin();
    const r = await request("close",signal);
    if (!r.ok) {
      if (lost(r)) return quarantine("none");
      settle("ready");
      return rejected(r.code);
    }
    settle("closed");
    return {kind:"closed",revision};
  }
  return {open,stageOpen,refresh,execute,extrudeProfile,checkpoint,queryStep,close,canSave,canOpenAnother,state:()=>({phase,revision})};
}
