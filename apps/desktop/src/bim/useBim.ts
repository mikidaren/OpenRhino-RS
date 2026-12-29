import { useCallback, useMemo, useState } from "react";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { Visibility } from "../scenes/model";
import { useSections, type Ports } from "./useSections";
import { useCompare } from "./useCompare";
import { mask } from "./display";
import type { createExactAppSessionV2 } from "../app/exactAppSessionV2";
import { applyAssignments } from "./assignments";
import { distinct, ids, type SourceLint } from "./sources";
import { readLabels } from "./ifc";

import type { createExactInteractionSelectionV2 } from "../app/exactInteractionSelectionV2";
import type { Item } from "./index";
import type { KernelViewportV2Binding } from "../viewport/kernelReadDisplay";
export function focusBody(
  item: Item,
  binding: KernelViewportV2Binding | undefined,
  fit: (change: (v: number) => number) => void,
) {
  if (!binding || binding.orderedPicking || item.locked || !item.cache) return;
  const pick = binding.resolveBody(item.cache);
  if (pick) {
    binding.picked(pick, "body");
    fit((v) => v + 1);
  }
}
const none = new Set<string>();
export function useBim(
  session: ReturnType<typeof createExactAppSessionV2>,
  view: KernelReadProjectionV2 | undefined,
  picks: ReturnType<typeof createExactInteractionSelectionV2>,
  ports: Ports,
) {
  const owner = session.active();
  const [source, setSource] = useState<{
    owner: object;
    texts: string[];
    guids: Set<string>;
    reports: SourceLint[];
    labels: ReturnType<typeof readLabels>;
  }>();
  const [filter, setFilter] = useState<{
    owner: object;
    hidden: Set<string>;
  }>();
  const prepareIfc = useCallback(
    (owner: object, bytes: Uint8Array) =>
      source?.owner === owner
        ? new TextEncoder().encode(
            distinct(new TextDecoder().decode(bytes), source.guids),
          )
        : bytes,
    [source],
  );
  const imported = useCallback(
    (owner: object, bytes: Uint8Array, lint?: unknown) => {
      let labels = new Map();
      const text = new TextDecoder().decode(bytes);
      try {
        labels = readLabels(text);
      } catch {
        /* Preserve native bodies if optional labels cannot be decoded. */
      }
      setSource((prev) => ({
        owner,
        texts: [...(prev?.owner === owner ? prev.texts : []), text],
        guids: new Set([
          ...(prev?.owner === owner ? prev.guids : []),
          ...ids(text),
        ]),
        reports: [
          ...(prev?.owner === owner ? prev.reports : []),
          ...(lint ? [lint as SourceLint] : []),
        ],
        labels:
          prev?.owner === owner ? new Map([...prev.labels, ...labels]) : labels,
      }));
      setFilter(undefined);
    },
    [],
  );
  const input = owner && source?.owner === owner ? source : undefined;
  const labels = useMemo(
    () => applyAssignments(view?.documentGraph, input?.labels),
    [view?.documentGraph, input],
  );
  const hidden = owner && filter?.owner === owner ? filter.hidden : none;
  const sections = useSections(owner, view, labels, ports, hidden);
  const comparison = useCompare(owner, view, labels, hidden);
  const visibility = useCallback(
    (base: Visibility | undefined) => mask(base, hidden),
    [hidden],
  );
  const ifc = useMemo(
    () =>
      !!labels || !!view?.caches.some((c) => /^ifc(4|2x3):/i.test(c.bodyId)),
    [view, labels],
  );
  return {
    prepareIfc,
    reports: input?.reports,
    editor:
      owner && view && ports.binding && !ports.binding.orderedPicking
        ? {
            session,
            owner,
            source: input?.texts ?? [],
            original: input?.labels,
          }
        : undefined,
    sections: { ...sections, session, view },
    mount: comparison.mount ?? sections.mount,
    comparison,
    imported,
    visibility,
    labels,
    hidden,
    ifc,
    update: (hidden: Set<string>) => {
      if (!owner) return;
      const selection = picks.get();
      if (hidden.size && view && selection.view === view) {
        const ids = new Set(selection.group?.bodies.map((p) => p.bodyId));
        if (selection.body) ids.add(selection.body.pick.bodyId);
        for (const p of selection.subObjects ?? []) ids.add(p.bodyId);
        const graph = view.documentGraph;
        if (
          ids.size &&
          (graph?.status === "ready"
            ? graph.objects.some((o) => ids.has(o.entityId) && hidden.has(o.id))
            : [...ids].some((id) => hidden.has(id)))
        )
          picks.clear();
      }
      setFilter({ owner, hidden });
    },
  };
}
