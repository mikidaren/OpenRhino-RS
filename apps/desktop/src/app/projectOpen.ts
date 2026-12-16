import type { Tomo3DProjectFile } from "../core/projectIO";
import { MIXED_CANONICAL_PROJECT_SCHEMA_VERSION } from "../core/canonicalProjectSchema";
import type { SketchRectangleOwners } from "./sketchRectangleOwners";

type DocumentStamp = { session: object; revision: number; graph: object };

/** Reserve intent before reading bytes. A failed newer request never revives
 * an older request. The live document can also change without another Open. */
export function createOpenGate(read: () => DocumentStamp) {
  let owner: object;
  return () => {
    const token = owner = {};
    const before = read();
    return {
      current: () => owner === token,
      unchanged: () => {
        const now = read();
        return owner === token && now.session === before.session &&
          now.revision === before.revision && now.graph === before.graph;
      },
    };
  };
}

export type OpenTicket = ReturnType<ReturnType<typeof createOpenGate>>;
export type OpenProjectPayload =
  | {kind:"legacy";project:Tomo3DProjectFile;migratedFromV1?:boolean}
  | {kind:"rectangle";project:Tomo3DProjectFile;owners:SketchRectangleOwners};
type OpenRead =
  | {kind:"project";payload:OpenProjectPayload}
  | {kind:"cad"}
  | {kind:"superseded"}
  | {kind:"error"; message:string};

// A renamed authority-bearing document still belongs to the project reader.
// Only inspect this when that reader has already rejected the payload.
function claimsProject(raw: string, isProjectApp: (value: unknown) => boolean): boolean {
  try {
    const root = JSON.parse(raw);
    return !!root && typeof root === "object" && !Array.isArray(root) &&
      (isProjectApp(root.app) || Object.prototype.hasOwnProperty.call(root, "exactBodies") ||
        Object.prototype.hasOwnProperty.call(root, "canonicalBodies") ||
        Object.prototype.hasOwnProperty.call(root, "canonicalDisplayIds") ||
        (typeof root.schemaVersion==="string" || typeof root.schemaVersion==="number") &&
          Number(root.schemaVersion)===MIXED_CANONICAL_PROJECT_SCHEMA_VERSION ||
        Object.prototype.hasOwnProperty.call(root, "cadLineReferences"));
  } catch {
    return false;
  }
}

function isRectangleVersionToken(token:string|undefined) {
  if (!token) return false;
  try {
    const value:unknown=JSON.parse(token);
    return (typeof value==="number" || typeof value==="string") && Number(value)===7;
  } catch {
    return false;
  }
}

// A cheap hint keeps ordinary V2/V6 files on their single legacy parse.
// The semantic pass inspects original root keys, not JSON's last duplicate.
function claimsRectangle(raw:string) {
  if (!raw.includes('"sketchRectangleOwners"') && !raw.includes('"ownedRectangleStyles"') &&
      !raw.includes("\\u") && !Array.from(raw.matchAll(/"schemaVersion"\s*:\s*("(?:[^"\\]|\\.)*"|[-+0-9.eE]+)/g))
        .some(([,token])=>isRectangleVersionToken(token))) return false;
  let depth=0;
  for(let i=0;i<raw.length;i++){
    const ch=raw[i];
    if(ch==="{" || ch==="["){depth++;continue;}
    if(ch==="}" || ch==="]"){depth--;continue;}
    if(ch!=='"')continue;
    const start=i;
    while(++i<raw.length&&raw[i]!=='"')if(raw[i]==="\\")i++;
    if(depth!==1 || i>=raw.length)continue;
    let colon=i+1;
    while(raw.charCodeAt(colon)<=32)colon++;
    if(raw[colon]!==":")continue;
    let key:unknown;
    try { key=JSON.parse(raw.slice(start,i+1)); } catch { continue; }
    if(key==="sketchRectangleOwners" || key==="ownedRectangleStyles")return true;
    if(key==="schemaVersion"){
      const token=/^\s*("(?:[^"\\]|\\.)*"|[-+0-9.eE]+)/.exec(raw.slice(colon+1))?.[1];
      if(isRectangleVersionToken(token))return true;
    }
  }
  return false;
}

/** The shared Import picker also accepts plain JSON that is not a project.
 * Only a completed probe may choose that fallback, never a failed read. */
export async function readOpenFile(
  ticket: OpenTicket, file: Pick<File,"name"|"text">, allowCad = false,
): Promise<OpenRead> {
  try {
    const raw = await file.text();
    if (!ticket.current()) return {kind:"superseded"};
    if (claimsRectangle(raw)) {
      const {deserializeSketchRectangleProject}=await import("../core/sketchRectangleProject");
      if (!ticket.current()) return {kind:"superseded"};
      const loaded=deserializeSketchRectangleProject(raw);
      return loaded.ok ? {kind:"project",payload:{kind:"rectangle",project:loaded.project,owners:loaded.owners}}
        : {kind:"error",message:loaded.error};
    }
    const io = await import("../core/projectIO");
    if (!ticket.current()) return {kind:"superseded"};
    const result = io.deserializeTomo3DProject(raw);
    if (result.ok) return {kind:"project",payload:{kind:"legacy",project:result.project,migratedFromV1:result.migratedFromV1}};
    if (allowCad && !io.isTomo3DProjectFileName(file.name) &&
        !claimsProject(raw, io.isTomo3DProjectApp)) return {kind:"cad"};
    return {kind:"error", message:result.error};
  } catch (error) {
    if (!ticket.current()) return {kind:"superseded"};
    const detail = error instanceof Error ? " " + error.message : "";
    return {kind:"error", message:`Failed to read ${file.name}.${detail}`};
  }
}
