/** History is indexed by untyped IDs. Never resolve an ambiguous endpoint.
 * Session-only links to previews/deleted objects have no file identity. */
export function projectHistoryLinks(
  raw: unknown,
  meshes: readonly {id?:string}[] = [],
  curves: readonly {id?:string}[] = [],
  mode: "save" | "open",
): [string,string][] {
  if (raw === undefined) return [];
  if (raw === null) throw Error("Invalid historyLinks");
  if (!Array.isArray(raw)) throw Error("Invalid historyLinks");
  if (!raw.length) return [];
  const safeMeshes = Array.isArray(meshes) ? meshes : [];
  const safeCurves = Array.isArray(curves) ? curves : [];
  const kinds = new Map<string,string>();
  function index(items:readonly {id?:string}[], kind:string) {
    for (const item of items ?? []) {
      const id = item && typeof item === "object" ? (item as {id?:unknown}).id : undefined;
      if (typeof id === "string" && id.trim()) kinds.set(id, kinds.has(id) ? "ambiguous" : kind);
    }
  }
  index(safeMeshes,"mesh");
  index(safeCurves,"curve");
  const links = new Map<string,string>();
  for (const pair of raw) {
    if (!Array.isArray(pair) || pair.length !== 2 || !pair.every(id => typeof id === "string" && id.trim())) {
      throw Error("Invalid history link");
    }
    const [child,parent] = pair;
    if (!kinds.has(child) || !kinds.has(parent)) {
      if (mode === "save") continue;
      throw Error("Missing history endpoint");
    }
    if (links.has(child) || kinds.get(child) === "ambiguous" || kinds.get(child) !== kinds.get(parent)) {
      throw Error("Ambiguous history endpoint");
    }
    links.set(child,parent);
  }
  // Iterative, linear walk, including very deep copy chains.
  const done = new Set<string>();
  for (const start of links.keys()) {
    if (done.has(start)) continue;
    const path = new Set<string>();
    let id:string|undefined = start;
    while (id && !done.has(id)) {
      if (path.has(id)) throw Error("Cyclic history link");
      path.add(id);
      id = links.get(id);
    }
    for (const member of path) done.add(member);
  }
  return [...links];
}
