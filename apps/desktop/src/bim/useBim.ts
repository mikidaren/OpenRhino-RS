import { useCallback, useMemo, useState } from "react";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { Visibility } from "../scenes/model";
import { useSections, type Ports } from "./useSections";
import { useCompare } from "./useCompare";
import { mask } from "./display";
import type { createExactAppSessionV2 } from "../app/exactAppSessionV2";
import { applyAssignments } from "./assignments";
import { distinct, ids, type SourceLint } from "./sources";
import { projectIfcSources } from "./projectSources";
import { readLabels } from "./ifc";
import { guidOf } from "./mapped";

import type { createExactInteractionSelectionV2 } from "../app/exactInteractionSelectionV2";
import type { Item } from "./index";
import type { KernelViewportV2Binding } from "../viewport/kernelReadDisplay";
export function focusBody(
  item: Item,
  binding: KernelViewportV2Binding | undefined,
  fit: (change: (v: number) => number) => void,
) {
  if (!binding || binding.orderedPicking || item.locked || item.hidden || !item.cache) return;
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
  const [, refresh] = useState(0);
  const [filter, setFilter] = useState<{owner: object; hidden: Set<string>}>();
  const entries = projectIfcSources(owner);
  const input = useMemo(() => {
    if (!entries.length) return undefined;
    const texts = entries.map(row => row.attachment.sourceUtf8);
    const reports: SourceLint[] = [];
    const labels: ReturnType<typeof readLabels> = new Map();
    for (const row of entries) {
      if (row.lint) reports.push(row.lint);
      try {
        for (const [key, value] of readLabels(row.attachment.sourceUtf8)) {
          labels.set(key, value);
        }
      } catch { /* The native source remains retained even if optional labels fail. */ }
    }
    return {texts,reports,labels};
  },[entries]);
  // App import handlers can outlive a render. Query the live native owner,
  // source registry and root identities at the actual file import boundary.
  const prepareIfc = useCallback((target:object,bytes:Uint8Array)=>{
    if(session.active()!==target)return bytes;
    const used=new Set<string>();
    for(const row of projectIfcSources(target))for(const guid of ids(row.attachment.sourceUtf8))used.add(guid);
    const graph=session.readProjection()?.documentGraph;
    if(graph?.status==="ready")for(const row of [...graph.objects,...graph.instances,...graph.definitions,...graph.groups]){
      const guid=guidOf(row.id);if(guid)used.add(guid);
    }
    if(!used.size)return bytes;
    const text=new TextDecoder("utf-8",{fatal:true,ignoreBOM:true}).decode(bytes),rekeyed=distinct(text,used);
    return text===rekeyed?bytes:new TextEncoder().encode(rekeyed);
  },[session]);
  const imported = useCallback((_owner:object,_bytes:Uint8Array,_lint?:unknown) => {
    refresh(v=>v+1);setFilter(undefined);
  },[]);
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
        if (ids.size) {
          let anyHidden = false;
          if (graph?.status === "ready") {
            const byEntityId = new Map<string, string>();
            for (const o of graph.objects) byEntityId.set(o.entityId, o.id);
            for (const id of ids) {
              if (hidden.has(byEntityId.get(id) ?? id)) {
                anyHidden = true;
                break;
              }
            }
          } else {
            for (const id of ids) {
              if (hidden.has(id)) {
                anyHidden = true;
                break;
              }
            }
          }
          if (anyHidden) picks.clear();
        }
      }
      setFilter({ owner, hidden });
    },
  };
}
