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
  checkAuthorityKeys(raw,new Set(["kernelCheckpoint","projectMetadata"]),"Rust session");
}

function checkAuthorityKeys(raw:string, owned:ReadonlySet<string>, kind:string):void {
  const keys: (Set<string> | null)[] = [];
  let authority = false;
  for (let i = 0; i < raw.length; i++) {
    const ch = raw[i];
    if (ch === "{" || ch === "[") {
      if (keys.length >= 128) throw Error((kind==="exact" ? "Exact" : kind)+" project exceeds nesting depth 128.");
      const check = keys.length === 0 || authority;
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
      const key: string = JSON.parse(raw.slice(start, i + 1));
      if (seen.has(key)) throw Error("Duplicate key in "+kind+" project.");
      seen.add(key);
      // Each top-level member owns a separate subtree.
      if (keys.length === 1) authority = owned.has(key);
    }
  }
}
