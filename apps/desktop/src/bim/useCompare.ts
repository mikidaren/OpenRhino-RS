import { useState, useMemo, useEffect, useRef } from "react";
import { compare, includes, type Scope } from "./compare";
import { buildIndex, type Item, type Semantic } from "./index";
import { mountOverlay, neutral, added } from "./overlay";
import type { KernelReadProjectionV2 } from "../app/kernelReadProjectionV2";
import type { loadReference } from "./reference";

type Reference = Awaited<ReturnType<typeof loadReference>>;
export function useCompare(
  owner: object | undefined,
  view: KernelReadProjectionV2 | undefined,
  labels: Map<string, Semantic> | undefined,
  hidden: Set<string>,
) {
  const [ref, setRef] = useState<Reference>();
  const [enabled, enable] = useState(true),
    [opacity, fade] = useState(0.68);
  const [status, setStatus] = useState("");
  const [scope, setScope] = useState<Scope>({});
  const [exceptions, setExceptions] = useState(new Map<string, boolean>());
  function limit(next: Scope) {
    setScope(next);
    setExceptions(new Map());
  }
  function toggleScope(next: Scope, show: boolean) {
    if (!ref) return;
    const updated = new Map(exceptions);
    for (const j of ref.index.items.values())
      if (includes(next, j)) updated.set(j.id, show);
    setExceptions(updated);
  }
  const job = useRef<AbortController>();
  function clear() {
    job.current?.abort();
    job.current = undefined;
    setRef(undefined);
    setStatus("");
  }
  useEffect(() => {
    clear();
    limit({});
    return () => job.current?.abort();
  }, [owner]);
  async function open(file: File) {
    clear();
    const controller = new AbortController();
    job.current = controller;
    setStatus("…");
    try {
      const result = await (
        await import("./reference")
      ).loadReference(file, controller.signal);
      if (!controller.signal.aborted) {
        setRef(result);
        enable(true);
        setStatus("");
      }
    } catch (e) {
      if (!controller.signal.aborted) setStatus(String(e));
    } finally {
      if (job.current === controller) job.current = undefined;
    }
  }
  const data = useMemo(() => {
    if (!ref || !view) return;
    const items = buildIndex(view, labels).items;
    return { items, ...compare(items.values(), ref.index.items.values()) };
  }, [ref, view, labels]);
  const mount = useMemo(() => {
    if (!ref || !data || !enabled) return;
    const colors = new Map<string, string>(),
      ghosts: Item[] = [];
    for (const i of data.items.values())
      colors.set(i.id, data.same.has(i.id) ? neutral : added);
    for (const j of ref.index.items.values()) {
      const i = data.partners.get(j.id);
      if (
        i
          ? data.same.has(i.id) || hidden.has(i.objectId)
          : !(exceptions.get(j.id) ?? includes(scope, j))
      )
        continue;
      ghosts.push(j);
    }
    const safeOpacity = Number.isFinite(opacity) ? Math.max(0, Math.min(1, opacity)) : 0.68;
    return mountOverlay(colors, ghosts, safeOpacity);
  }, [ref, data, enabled, hidden, scope, opacity, exceptions]);
  return {
    open,
    clear,
    status,
    name: ref?.name,
    rows: data?.rows,
    enabled,
    enable,
    fade,
    opacity,
    mount,
    limit,
    toggleScope,
  };
}
