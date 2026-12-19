import { useEffect, useSyncExternalStore } from "react";
import {
  loadRhinoCommandCopy, rhinoCommandCopyReady, subscribeRhinoCommandCopy,
  type RhinoCommandSpec,
} from "../rhino/commands";

export function requestRhinoCommandCopy(): void {
  // An optional tooltip request must never block commands or create a rejected
  // event promise. The underlying loader lets a later interaction retry.
  void loadRhinoCommandCopy().catch(() => {});
}

const notHydrated = () => false;
export function useRhinoCommandCopy(demand = false): void {
  useSyncExternalStore(subscribeRhinoCommandCopy, rhinoCommandCopyReady, notHydrated);
  useEffect(() => {
    if (demand) requestRhinoCommandCopy();
  }, [demand]);
}

export const commandCopyTooltipEvents = {
  onPointerEnter: requestRhinoCommandCopy,
  onFocus: requestRhinoCommandCopy,
};

export function formatRhinoCommandTooltip(
  spec: Pick<RhinoCommandSpec,"name"|"aliases"|"shortcut"|"summary">, summary = spec.summary,
): string {
  const aliases = spec.aliases.length ? ` [${spec.aliases.join("] [")}]` : "";
  const shortcut = spec.shortcut ? ` (${spec.shortcut})` : "";
  return spec.name + aliases + shortcut + (summary ? " — " + summary : "");
}
