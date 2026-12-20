import type { SubObjectKind } from "../../../types/blueprint";
import type { SubDChainSession } from "../../subdChainSession";
import type { SubDRegionSession } from "../../subdRegionSession";
import type { GuardedEdgePick } from "../../rhino/moveSubDGuarded";
import type { ParsedCommand } from "../../../rhino/commands";

interface StartChainCommandPorts {
  subDPostSelectKind: SubObjectKind | null;
  softCreaseAbort: React.MutableRefObject<AbortController | null>;
  chainRef: React.MutableRefObject<SubDChainSession | SubDRegionSession | GuardedEdgePick | null>;
  lastNonEnterCommandRef: React.MutableRefObject<ParsedCommand | null>;
  advanceEdgeFilter: () => boolean;
  cancelEdgeFilter: () => void;
  finishChain: (stage: "cancel" | "accept") => boolean;
}
export interface StartChainCommandInput {
  parsed: ParsedCommand;
  name: string;
}

export function startChainCommand(ports: StartChainCommandPorts, input: StartChainCommandInput) {
  const {
    subDPostSelectKind, softCreaseAbort, chainRef, lastNonEnterCommandRef, advanceEdgeFilter,
    cancelEdgeFilter, finishChain,
  } = ports;
  const { parsed, name } = input;
  if (!/^(?:save|saveas)$/i.test(name)) softCreaseAbort.current?.abort();
  if (name.toLowerCase() !== "enter") lastNonEnterCommandRef.current = parsed;
  const pendingKind = chainRef.current?.kind ?? subDPostSelectKind;
  if (chainRef.current && !/^(?:save|saveas)$/i.test(name)) {
    if (name.toLowerCase()==="enter") { finishChain("accept"); return; }
    finishChain("cancel");
  }
  if (!/^(?:save|saveas)$/i.test(name)) {
    if (name.toLowerCase()==="enter" && advanceEdgeFilter()) return;
    cancelEdgeFilter();
  }
  return { pendingKind };
}
