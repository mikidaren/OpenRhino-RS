/** Only the trusted App adapter may resolve an editable selection. Names,
 * array positions, provider output and script text are not target authority. */
export interface AiEditBinding {
  readonly session: object;
  readonly revision: number;
  readonly targetIds: readonly string[];
}

declare const ticketBrand: unique symbol;
export type AiEditTicket = { readonly [ticketBrand]: never };

type Rejection = "stale" | "unknown-ticket" | "stage-failed" | "commit-rejected";
type Failure = { readonly ok: false; readonly reason: Rejection };
type Staged<Patch> = { readonly preview: string; readonly patch: Patch };

interface Host<Draft, Patch> {
  readBinding(): AiEditBinding | null;
  /** Read only the data needed to stage the edit. No setters or live handles. */
  readDraft(targetIds: readonly string[]): Draft;
  /** Publish one complete patch through the synchronous document transaction.
   * False must mean that nothing was written. A thrown error is propagated
   * (the ticket is still spent), since the publication outcome is unknown. */
  commit(patch: Patch): boolean;
}

function capture(binding: AiEditBinding | null) {
  if (!binding || !Number.isSafeInteger(binding.revision) || binding.revision < 0) return null;
  const targetIds = Object.freeze([...binding.targetIds].sort());
  if (!targetIds.length || targetIds.some((id, i) => !id.trim() || id === targetIds[i - 1])) return null;
  return { session: binding.session, revision: binding.revision, targetIds };
}

function fail(reason: Rejection): Failure { return { ok: false, reason }; }

/** App-local coordinator, not a parser or another undo stack. Reuse the
 * command's existing domain validation in stage(). Stage may fail after any
 * step: it sees a detached draft and returns at most one cloneable patch.
 * Only expose preview text and the opaque ticket to the local panel. Keep
 * all of this out of provider requests and saved projects. */
export function createAiEditTransaction<Draft, Patch>(host: Host<Draft, Patch>) {
  let generation = Symbol();
  let pending: {
    ticket: AiEditTicket;
    current: () => boolean;
    patch: Patch;
  } | undefined;

  function invalidate() {
    generation = Symbol();
    pending = undefined;
  }

  function begin() {
    invalidate();
    const attempt = generation;
    const binding = capture(host.readBinding());
    if (!binding) return null;
    const start = binding;
    let prepared = false;

    function current() {
      if (generation !== attempt) return false;
      const live = capture(host.readBinding());
      return generation === attempt && !!live && live.session === start.session &&
        live.revision === start.revision && live.targetIds.length === start.targetIds.length &&
        live.targetIds.every((id, i) => id === start.targetIds[i]);
    }

    return {
      prepare(stage: (draft: Draft, targetIds: readonly string[]) => Staged<Patch> | null) {
        if (prepared) return fail("stale");
        prepared = true;
        if (!current()) return fail("stale");
        let candidate: Staged<Patch>;
        try {
          const draft = structuredClone(host.readDraft(start.targetIds));
          if (!current()) return fail("stale");
          const staged = stage(draft, start.targetIds);
          if (!staged?.preview.trim()) return fail("stage-failed");
          candidate = { preview: staged.preview, patch: structuredClone(staged.patch) };
        } catch {
          return fail("stage-failed");
        }
        if (!current()) return fail("stale");
        const ticket = Object.freeze({}) as AiEditTicket;
        pending = { ticket, current, patch: candidate.patch };
        return { ok: true as const, ticket, preview: candidate.preview };
      },
    };
  }

  function confirm(ticket: AiEditTicket) {
    const candidate = pending;
    if (!candidate || candidate.ticket !== ticket) return fail("unknown-ticket");
    pending = undefined; // Spend before revalidation or calling into the host.
    if (!candidate.current()) return fail("stale");
    return host.commit(candidate.patch) ? { ok: true as const } : fail("commit-rejected");
  }

  return { begin, confirm, invalidate };
}
