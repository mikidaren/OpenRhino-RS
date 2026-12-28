/** Resolve single-source wire relays without changing the ordered wire list or
 * evaluating the data flowing through it. A non-transparent relay can still
 * be an endpoint; an unresolved chain or cycle has no replacement. */
export function resolveGhRelaySources<T extends {
  sourceGuid: string;
  sourceIndex?: number;
  targetGuid: string;
}>(
  wires: readonly T[],
  relayIds: ReadonlySet<string>,
  knownSources: ReadonlySet<string>,
  hasSingleOutput: (sourceGuid: string) => boolean = () => false,
): Map<string, T> {
  const key = (guid: string) => guid.trim().toLowerCase();
  const incoming = new Map<string, T | null>();
  for (const wire of wires) {
    const id = key(wire.targetGuid);
    if (!relayIds.has(id)) continue;
    const prior = incoming.get(id);
    if (prior === undefined) incoming.set(id, wire);
    // Param Source items and definition-level wire records can repeat the
    // same connection. Different upstream ports are genuinely multi-source.
    else if (prior) {
      const source = key(wire.sourceGuid);
      if (key(prior.sourceGuid) !== source || (prior.sourceIndex !== wire.sourceIndex &&
          !((prior.sourceIndex ?? 0) === 0 && (wire.sourceIndex ?? 0) === 0 && hasSingleOutput(source)))) {
        incoming.set(id, null);
      }
    }
  }

  const memo = new Map<string, T | null>();
  const resolved = new Map<string, T>();
  for (const id of relayIds) {
    if (memo.has(id)) continue;
    const path = new Set<string>();
    let at = id;
    let terminal: T | null = null;
    while (!path.has(at)) {
      if (memo.has(at)) {
        terminal = memo.get(at) ?? null;
        break;
      }
      const wire = incoming.get(at);
      if (!wire) break;
      path.add(at);
      const source = key(wire.sourceGuid);
      if (!incoming.get(source)) {
        if (knownSources.has(source)) terminal = wire;
        break;
      }
      at = source;
    }
    if (path.size === 0) memo.set(id, null);
    for (const relay of path) {
      memo.set(relay, terminal);
      if (terminal) resolved.set(relay, terminal);
    }
  }
  return resolved;
}
