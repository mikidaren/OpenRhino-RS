// Call only after JSON.parse has validated syntax. Its object (and even a
// reviver) sees only the last value of each key. Check the original spelling
// before accepting document ownership, without rebuilding the mesh arrays.
export function checkExactProjectKeys(raw: string, mixed = false): void {
  checkAuthorityKeys(raw, new Set(mixed
    ? ["canonicalBodies","canonicalDisplayIds","meshes"] : ["canonicalBodies","exactBodies"]), "exact");
}

export function checkRetainedDxfProjectKeys(raw: string): void {
  checkAuthorityKeys(raw, new Set(["cadLineReferences"]), "retained CAD");
}

export function checkSketchRectangleProjectKeys(raw:string):void {
  checkAuthorityKeys(raw,new Set(["project","sketchRectangleOwners","ownedRectangleStyles"]),"rectangle");
}

export function checkKernelSessionProjectKeys(raw:string):void {
  checkAuthorityKeys(raw,new Set(["kernelCheckpoint","projectMetadata","ifcSources"]),"Rust session");
}

type Result = {kind:"ready"; value:Record<string,unknown>} |
  {kind:"rejected"; code:"invalid-json"|"duplicate-key"|"input-limit"};

/** A command-line literal only (not a persistence/archive size budget). */
const MAX_BYTES = 256 * 1024;
const MAX_DEPTH = 32;

/** Parse a bounded command literal, checking every object (including array members). */
export function decodeExactJsonLiteral(raw: string): Result {
  if (raw.length > MAX_BYTES || new TextEncoder().encode(raw).byteLength > MAX_BYTES)
    return {kind:"rejected",code:"input-limit"};
  let value: unknown;
  try { value = JSON.parse(raw); }
  catch { return {kind:"rejected",code:"invalid-json"}; }
  if (!value || typeof value !== "object" || Array.isArray(value))
    return {kind:"rejected",code:"invalid-json"};
  const code = scanKeys(raw, undefined, MAX_DEPTH);
  return code ? {kind:"rejected",code} : {kind:"ready",value:value as Record<string,unknown>};
}

function checkAuthorityKeys(raw:string, owned:ReadonlySet<string>, kind:string):void {
  const code = scanKeys(raw, owned, 128);
  if (code === "input-limit") throw Error((kind==="exact" ? "Exact" : kind)+" project exceeds nesting depth 128.");
  if (code === "duplicate-key") throw Error("Duplicate key in "+kind+" project.");
}

// With owned keys, preserve the archive's existing compatibility scope.
// Without them every object in the authored command is authoritative.
function scanKeys(raw:string, owned:ReadonlySet<string>|undefined, maxDepth:number):"duplicate-key"|"input-limit"|undefined {
  if (typeof raw !== "string") return undefined;
  const keys: (Set<string> | null)[] = [];
  let authority = false;
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i];
    if (ch === "{" || ch === "[") {
      if (keys.length >= maxDepth) return "input-limit";
      const check = !owned || keys.length === 0 || authority;
      keys.push(check && ch === "{" ? new Set<string>() : null);
    } else if (ch === "}" || ch === "]") {
      keys.pop();
    } else if (ch === '"') {
      const start = i;
      while (++i < raw.length && raw[i] !== '"') {
        if (raw[i] === "\\") i++; // skip escaped quotes and backslashes
      }
      const seen = keys[keys.length - 1];
      if (!seen) continue;
      let next = i + 1;
      while (raw.charCodeAt(next) <= 32) next++;
      if (raw[next] !== ":") continue; // string value, not a key
      let key: string;
      try { key = JSON.parse(raw.slice(start, i + 1)); }
      catch { return "duplicate-key"; }
      if (typeof key !== "string") return "duplicate-key";
      if (seen.has(key)) return "duplicate-key";
      seen.add(key);
      // Each top-level member owns a separate subtree.
      if (owned && keys.length === 1) authority = owned.has(key);
    }
  }
}
