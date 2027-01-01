import type {KernelSessionProjectArchive} from "../core/kernelSessionProject";
import type { Tomo3DProjectFile } from "../core/projectIO";
import { MIXED_CANONICAL_PROJECT_SCHEMA_VERSION } from "../core/canonicalProjectSchema";
import type { SketchRectangleOwners } from "./sketchRectangleOwners";

type DocumentStamp = { session: object; revision: number; graph: object; rustRevision?:object; rustLocked?:boolean };

/** A published zero-body revision may still contain Rust Undo/Redo history. */
export function rustProjectProtected(view:{revision:number}|undefined,commands:{ownsHistory():boolean}|null) {
  return (view?.revision??0)>0 || commands?.ownsHistory()===true;
}

/** Reserve intent before reading bytes. A failed newer request never revives
 * an older request. The live document can also change without another Open. */
export function createOpenGate(read: () => DocumentStamp) {
  let owner: object|undefined;
  const capture = (token:object|undefined) => {
    const before = read();
    return {
      initiallyRustLocked: before.rustLocked===true,
      current: () => owner === token,
      unchanged: () => {
        const now = read();
        return owner === token && now.session === before.session &&
          now.revision === before.revision && now.graph === before.graph &&
          now.rustRevision === before.rustRevision && now.rustLocked === before.rustLocked;
      },
    };
  };
  // Observe an in-flight file sniff without superseding an Open/New or
  // reserving an intent for unrelated files that use the ordinary importer.
  const begin=()=>{
    const {current,unchanged}=capture(owner={});
    return {current,unchanged};
  };
  return Object.assign(begin,{observe:()=>capture(owner)});
}

export type OpenTicket = ReturnType<ReturnType<typeof createOpenGate>>;
export type OpenProjectPayload =
  | {kind:"legacy";project:Tomo3DProjectFile;migratedFromV1?:boolean;standaloneBlueprint?:true}
  | {kind:"rectangle";project:Tomo3DProjectFile;owners:SketchRectangleOwners}
  | {kind:"kernelSession";project:Tomo3DProjectFile;archive:KernelSessionProjectArchive};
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
    // The project decoder already reported the syntax error. A recognizable
    // mixed header must preserve that error instead of entering CAD routing.
    return claimsRoot(raw,(key,offset)=>
      key==="canonicalBodies" || key==="canonicalDisplayIds" ||
      key==="schemaVersion" && isVersionToken(versionToken(raw,offset),MIXED_CANONICAL_PROJECT_SCHEMA_VERSION));
  }
}

function isVersionToken(token:string|undefined,version:number) {
  if (!token) return false;
  try {
    const value:unknown=JSON.parse(token);
    return (typeof value==="number" || typeof value==="string") && Number(value)===version;
  } catch {
    return false;
  }
}

function versionToken(raw:string,offset:number) {
  return /^\s*("(?:[^"\\]|\\.)*"|[-+0-9.eE]+)(?=\s|[,}]|$)/.exec(raw.slice(offset))?.[1];
}

// Only claim literal keys of the initial root object, not nested JSON or
// strings that merely quote a marker. A parseable prefix may end mid-value.
function claimsRoot(raw:string,accept:(key:string,valueOffset:number)=>boolean) {
  let i=raw.charCodeAt(0)===0xfeff ? 1 : 0;
  while(raw.charCodeAt(i)<=32)i++;
  if (raw[i]!=="{") return false;
  const closing=["}"];
  let previous="{";
  for(i++;i<raw.length && closing.length;i++){
    const ch=raw[i]!;
    if (raw.charCodeAt(i)<=32) continue;
    if(ch==="{" || ch==="[") closing.push(ch==="{"?"}":"]");
    else if(ch==="}" || ch==="]"){
      if (closing.pop()!==ch) return false;
    } else if(ch==='"'){
      const start=i;
      while(++i<raw.length&&raw[i]!=='"')if(raw[i]==="\\")i++;
      if(closing.length===1 && i<raw.length && (previous==="{" || previous===",")){
        let colon=i+1;
        while(raw.charCodeAt(colon)<=32)colon++;
        if(raw[colon]===":"){
          let key:unknown;
          try { key=JSON.parse(raw.slice(start,i+1)); } catch { /* malformed key */ }
          if(typeof key==="string" && accept(key,colon+1))return true;
        }
      }
    }
    previous=ch;
  }
  return false;
}

// A cheap hint keeps ordinary V2/V6 files on their single legacy parse.
// The semantic pass inspects original root keys, not JSON's last duplicate.
function claimsRectangle(raw:string) {
  if (!raw.includes('"sketchRectangleOwners"') && !raw.includes('"ownedRectangleStyles"') &&
      !raw.includes("\\u") && !Array.from(raw.matchAll(/"schemaVersion"\s*:\s*("(?:[^"\\]|\\.)*"|[-+0-9.eE]+)/g))
        .some(([,token])=>isVersionToken(token,7))) return false;
  return claimsRoot(raw,(key,offset)=>key==="sketchRectangleOwners" || key==="ownedRectangleStyles" ||
    key==="schemaVersion" && isVersionToken(versionToken(raw,offset),7));
}

/** The shared Import picker also accepts plain JSON that is not a project.
 * Only a completed probe may choose that fallback, never a failed read. */
export async function readOpenFile(
  ticket: OpenTicket, file: Pick<File,"name"|"text">, allowCad = false,
): Promise<OpenRead> {
  try {
    const raw = await file.text();
    if (!ticket.current()) return {kind:"superseded"};
    if ((raw.includes("kernelCheckpoint")||raw.includes("tomo3d.project.kernel-session/")||raw.includes("\\u"))&&
        claimsRoot(raw,(k,offset)=>k==="kernelCheckpoint"||k==="schemaVersion"&&
          (()=>{try{return String(JSON.parse(versionToken(raw,offset)??"null")).startsWith("tomo3d.project.kernel-session/");}catch{return false;}})())) {
      const {decodeKernelSessionProject}=await import("../core/kernelSessionProject");
      if(!ticket.current())return {kind:"superseded"};
      const decoded=decodeKernelSessionProject(raw);
      return decoded.kind==="session" ? {kind:"project",payload:{kind:"kernelSession",project:decoded.archive.projectMetadata,archive:decoded.archive}} :
        {kind:"error",message:decoded.kind==="error"?decoded.message:"Invalid Rust project archive."};
    }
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
    if (result.ok) return {kind:"project",payload:{kind:"legacy",project:result.project,migratedFromV1:result.migratedFromV1,
      ...(result.standaloneBlueprint && /\.orbp$/i.test(file.name) ? {standaloneBlueprint:true} : {})}};
    if (allowCad && !io.isTomo3DProjectFileName(file.name) &&
        !claimsProject(raw, io.isTomo3DProjectApp)) return {kind:"cad"};
    return {kind:"error", message:result.error};
  } catch (error) {
    if (!ticket.current()) return {kind:"superseded"};
    const detail = error instanceof Error ? " " + error.message : "";
    return {kind:"error", message:`Failed to read ${file.name}.${detail}`};
  }
}
