import type { SessionStepOutcome } from "../rhino/interactive";
import type { InteractiveSessionState } from "../types/blueprint";

type Source = Readonly<{id:string; owner:object}>;
export type OrdinaryScaleState =
  | {kind:"legacy" | "blocked"}
  | Readonly<{kind:"ready"; document:object; revision:number; viewport:number; sources:readonly Source[]}>;

function sameIds(a:readonly string[],b:readonly string[]) {
  const wanted = new Set(a);
  return wanted.size > 0 && wanted.size === a.length && wanted.size === b.length &&
    new Set(b).size === b.length && b.every(id=>wanted.has(id));
}

/** Only an accepted pivot in ordinary Rhino Scale can arm an ephemeral receipt.
 * The live source and all targets must still be materializable before publishing.
 * Never adopt a newer stamp just because the session cloned at its next point. */
export function createOrdinaryScaleGuard() {
  const armed = new WeakMap<InteractiveSessionState,Readonly<{
    ids:readonly string[];
    state:Extract<OrdinaryScaleState,{kind:"ready"}>;
  }>>();
  return (previous:InteractiveSessionState | null,outcome:SessionStepOutcome,
    read:(ids:readonly string[])=>OrdinaryScaleState) => {
    if (previous?.commandName !== "Scale" || outcome.status === "cancel") return true;
    const next = outcome.session;
    const ticket = armed.get(previous);
    if (!ticket) {
      if (previous.options.__selecting !== "Yes" && previous.pickedPoints.length === 0 &&
          outcome.status === "continue" && next?.commandName === "Scale" && next.pickedPoints.length === 1) {
        const ids = [...previous.selectedTargetIds];
        const state = read(ids);
        if (state.kind === "blocked") return false;
        if (state.kind === "ready") {
          if (!sameIds(ids,next.selectedTargetIds) || !sameIds(ids,state.sources.map(source=>source.id))) return false;
          armed.set(next,{ids,state:{...state,sources:[...state.sources]}});
        }
      }
      return true;
    }

    const live = read(ticket.ids);
    if (live.kind !== "ready" || live.document !== ticket.state.document || live.revision !== ticket.state.revision ||
        live.viewport !== ticket.state.viewport || !sameIds(ticket.ids,previous.selectedTargetIds) ||
        !sameIds(ticket.ids,live.sources.map(source=>source.id))) return false;
    const owners = new Map(live.sources.map(({id,owner})=>[id,owner]));
    if (ticket.state.sources.some(({id,owner})=>owners.get(id)!==owner)) return false;

    if (outcome.status === "commit") {
      return outcome.transformAction?.kind === "scale" && sameIds(ticket.ids,outcome.transformAction.targetIds);
    }
    if (next?.commandName === "Scale" && sameIds(ticket.ids,next.selectedTargetIds)) {
      armed.set(next,ticket);
      return true;
    }
    return false;
  };
}
