import type {KernelSessionProjectSourceV2} from "./kernelSessionProjectHostV2";
import { unpack,validatePackagedResources } from "../tomoAsset/archive";
import { isTomo3DProjectFileName, probesProjectFile } from "../core/projectFileNames";
import {
  MAX_KERNEL_PROJECT_BYTES, MAX_LEGACY_PROJECT_BYTES, oversizedSessionJson, projectByteLimitLabel,
} from "./projectSizeProbe";
import type { ChangeEvent } from "react";
import type { CurveData, TriMeshData } from "../types/blueprint";
import { readOpenFile, type createOpenGate, type OpenProjectPayload, type OpenTicket } from "./projectOpen";
import type { FileNotice } from "./projectPersistence";

/** Capability created only by the standalone New command after discard confirmation. */
export type ConfirmedExactNewV2 = Readonly<{
  view: import("./kernelReadProjectionV2").KernelReadProjectionV2;
  current:()=>boolean;
}>;
export type ApplyProject = (ticket:OpenTicket,payload:OpenProjectPayload,sourceName?:string,creating?:boolean,v2Archive?:KernelSessionProjectSourceV2,confirmedNew?:ConfirmedExactNewV2,installAssets?:()=>void)=>Promise<boolean>;
type CadGeometry = {meshes:TriMeshData[];curves:CurveData[]};
type ProjectIngress = {
  restoreAssets?:(assets?:import("../tomoAsset/archive").ProjectAssets)=>void;
  beginOpen:()=>OpenTicket; beginDocumentIntent:ReturnType<typeof createOpenGate>; applyTomo3DProject:ApplyProject;
  importGrasshopperFile:(file:File,ticket?:OpenTicket)=>Promise<boolean>;
  importReferenceImage:(file:File)=>Promise<void>;
  importStep:(file:File,current?:()=>boolean)=>Promise<unknown>; importIfc?:(file:File,current?:()=>boolean)=>Promise<unknown>; importNativeRhino:(file:File,current:()=>boolean)=>Promise<unknown>;
  captureNativeRhino:()=>()=>boolean;
  openCadFile:(file:File)=>Promise<void>; openSkpFile:(file:File)=>Promise<void>;
  handleImportedGeometry:(result:CadGeometry,name:string)=>void;
  tomo3dmLabel:string; log:FileNotice; setStatus:(status:string)=>void;
};
// Recognize only the browser writer's explicitly identified META envelope.
// This is routing, not validation of every geometry chunk. Keep malformed,
// unrecognized, or over-budget metadata on the original strict Rhino path.
async function hasTomoWriterMeta(file:File):Promise<boolean>{
  if(file.size<58)return false; // fixed prefix + META header, JSON and END
  const h=await file.slice(40,48).arrayBuffer();
  if(h.byteLength!==8||new DataView(h).getUint32(0,false)!==0x4d455441)return false; // META
  const n=new DataView(h).getUint32(4,true);
  if(n<2||n>1024*1024||48+n>file.size-8)return false;
  const tail=await file.slice(file.size-8).arrayBuffer();
  if(tail.byteLength!==8||new DataView(tail).getUint32(0,false)!==0x454e4420||
     new DataView(tail).getUint32(4,true)!==0)return false; // END, empty
  const bytes=await file.slice(48,48+n).arrayBuffer();
  if(bytes.byteLength!==n)return false;
  try{
    const m=JSON.parse(new TextDecoder("utf-8",{fatal:true}).decode(bytes));
    return m?.format==="OpenNURBS v6"&&m.generator==="TOMO3D"&&m.version===60&&
      Number.isSafeInteger(m.meshCount)&&m.meshCount>=0&&Number.isSafeInteger(m.curveCount)&&m.curveCount>=0&&
      Array.isArray(m.layers)&&Array.isArray(m.meshProps)&&m.meshProps.length===m.meshCount;
  }catch{return false;}
}
export function createProjectIngress({
  restoreAssets,beginOpen,beginDocumentIntent,applyTomo3DProject,importGrasshopperFile,importReferenceImage,
  importStep,importIfc,importNativeRhino,captureNativeRhino,openCadFile,openSkpFile,handleImportedGeometry,tomo3dmLabel,log,setStatus,
}:ProjectIngress) {
  // Empty input has no route. Otherwise only a recognized native header claims it.
  async function tryNative3dm(file:File):Promise<boolean>{
    if(!/\.3dm$/i.test(file.name))return false;
    if(file.size===0){log("error","Import: the selected .3dm file is empty.");return true;}
    const current=captureNativeRhino(), origin=beginDocumentIntent.observe();
    try{
      const prefix=await file.slice(0,40).arrayBuffer();
      const header=new TextDecoder().decode(prefix.slice(0,32));
      if(!header.startsWith("3D Geometry File Format")||(header==="3D Geometry File Format       60"&&prefix.byteLength>=40&&new DataView(prefix).getUint32(32,true)===6))return false;
      if(header==="3D Geometry File Format       60"&&prefix.byteLength===40){
        const v=new DataView(prefix);
        if(v.getUint32(32,true)===60&&v.getUint32(36,true)===6){
          const fresh=()=>current()&&origin.unchanged();
          let identified:boolean;
          try{identified=await hasTomoWriterMeta(file);}
          catch{if(fresh())log("error","Import: could not read the .3dm header.");return true;}
          if(identified){
            // This newly identified exchange format is legacy scene geometry.
            // Never fall through to a second sniff or a newly captured authority.
            if(!fresh())return true;
            if(origin.initiallyRustLocked){log("error","Import: TOMO exchange geometry requires a writable legacy scene.");return true;}
            try{
              const bytes=new Uint8Array(await file.arrayBuffer());
              if(!fresh())return true;
              const {importCadFileBytes}=await import("../core/geometry/cadIoImport");
              if(!fresh())return true;
              const result=importCadFileBytes(file.name,bytes);
              if(!fresh())return true;
              if(result.meshes.length||result.curves.length)handleImportedGeometry(result,file.name);
              else log("error","Import: no geometry found in the TOMO exchange file.");
            }catch{if(fresh())log("error","Import: could not read the TOMO exchange file.");}
            return true;
          }
        }
      }
      if(current())await importNativeRhino(file,current);
    }catch{if(current())log("error",`Import: failed to read ${file.name}.`);}
    return true;
  }

  // Return false only for plain non-project JSON in the shared importer.
  async function routeProjectFile(ticket: OpenTicket, file: File, allowCad = false) {
    let packageAssets:import("../tomoAsset/archive").ProjectAssets|undefined;
    let oldCliProject=false;
    if(/\.tomo3d$/i.test(file.name)){
      try {
        // Older CLI Bake wrote the raw /2 JSON under the package suffix.
        // Its writer begins with a root object. Only the strict V2 decoder
        // and real native stage below may admit this compatibility path.
        const prefix=new Uint8Array(await file.slice(0,1).arrayBuffer());
        if(!ticket.current())return true;
        oldCliProject=prefix[0]===0x7b;
        if(oldCliProject){
          if(file.size>MAX_KERNEL_PROJECT_BYTES){
            log("error","Open: project file exceeds "+projectByteLimitLabel(MAX_KERNEL_PROJECT_BYTES)+".");
            return true;
          }
        }else{
          const {project,assets}=await unpack(file);
          if(!ticket.current())return true;
          if(project.size>MAX_KERNEL_PROJECT_BYTES||!restoreAssets)throw Error();
          await validatePackagedResources(assets,ticket.unchanged);
          if(!ticket.unchanged())return true;
          packageAssets=assets;
          file=new File([project],file.name+".json");
        }
      } catch(error) {
        if(ticket.current())log("error","Open: invalid TOMO Asset package."+(error instanceof Error?" "+error.message:""));
        return true;
      }
    }
    let legacyInput:Pick<File,"name"|"text">=file;
    const probe=probesProjectFile(file.name),tomo=/\.tomo$/i.test(file.name);
    let tryKernel=probe&&file.size<=MAX_LEGACY_PROJECT_BYTES;
    if (probe && file.size>MAX_LEGACY_PROJECT_BYTES) {
      try {
        // .tomo reserves the project route. A shared .json picker still
        // admits ordinary large JSON on its existing non-kernel codec.
        if(tomo&&file.size>MAX_KERNEL_PROJECT_BYTES){
          if(ticket.current())log("error","Open: project file exceeds "+projectByteLimitLabel(MAX_KERNEL_PROJECT_BYTES)+".");
          return true;
        }
        tryKernel=await oversizedSessionJson(file,ticket.current);
        if(!ticket.current())return true;
        const limit=tryKernel?MAX_KERNEL_PROJECT_BYTES:MAX_LEGACY_PROJECT_BYTES;
        if((tryKernel||tomo||packageAssets)&&file.size>limit){
          log("error","Open: project file exceeds "+projectByteLimitLabel(limit)+".");
          return true;
        }
      } catch {
        if(ticket.current())log("error",`Open: failed to read ${file.name}.`);
        return true;
      }
    }
    if(oldCliProject&&!tryKernel){
      if(ticket.current())log("error","Open: invalid TOMO Asset package.");
      return true;
    }
    if (tryKernel) {
      let body:string;
      try { body=await file.text(); }
      catch { if(ticket.current())log("error",`Open: failed to read ${file.name}.`);return true; }
      legacyInput={name:file.name,text:async()=>body};
      if(!ticket.current())return true;
      let decode:typeof import("./kernelSessionProjectHostV2").decodeKernelSessionProjectV2;
      try {
        ({decodeKernelSessionProjectV2:decode}=await import("./kernelSessionProjectHostV2"));
      } catch {
        if(ticket.current())log("error","Open: the Rust project decoder could not load.");
        return true;
      }
      if(!ticket.current())return true;
      const decoded=decode(body);
      if(decoded.kind==="error"){log("error","Open: "+decoded.message);return true;}
      if(oldCliProject&&decoded.kind!=="session"){
        log("error","Open: invalid TOMO Asset package.");return true;
      }
      if(decoded.kind==="session") {
        // The admitted archive owns the opaque checkpoint; no later legacy
        // route needs the full text while the native stage is running.
        body="";
        const payload={kind:"legacy" as const,project:decoded.archive.projectMetadata};
        if(packageAssets)await applyTomo3DProject(ticket,payload,file.name,false,decoded,undefined,()=>restoreAssets?.(packageAssets));
        else await applyTomo3DProject(ticket,payload,file.name,false,decoded);
        return true;
      }
    }
    const read = await readOpenFile(ticket, legacyInput, allowCad);
    if (!ticket.current() || read.kind === "superseded") return true;
    if (read.kind === "error") {
      log("error", `Open: ${read.message}`);
      setStatus(`Open failed: ${read.message}`);
      return true;
    }
    if (read.kind === "cad") return false;
    if(packageAssets)await applyTomo3DProject(ticket,read.payload,file.name,false,undefined,undefined,()=>restoreAssets?.(packageAssets));
    else await applyTomo3DProject(ticket,read.payload,file.name);
    return true;
  }

  async function onImportFile(e: ChangeEvent<HTMLInputElement>) {
      const file = e.target.files?.[0];
      e.target.value = "";
      if (!file) return;
      if (/\.(jpe?g|png)$/i.test(file.name)) {
        await importReferenceImage(file);
        return;
      }
      /* Q-23B: Grasshopper files picked through the shared Import picker
         load into the Blueprint editor instead of the CAD importer. */
      if (/\.(gh|ghx)$/i.test(file.name)) {
        await importGrasshopperFile(file);
        return;
      }
      /* Q-16B: a project file picked through the shared Import picker
         (File > Open routes here) restores the full document. Plain .json
         that is not a project (e.g. glTF) falls through to CAD import. */
      const ticket = probesProjectFile(file.name) ? beginOpen() : undefined;
      if (ticket && await routeProjectFile(ticket, file, true)) return;
      if (/\.(step|stp)$/i.test(file.name)){await importStep(file,captureNativeRhino());return;}
      if (/\.ifc$/i.test(file.name)&&importIfc){await importIfc(file,captureNativeRhino());return;}
      /* Wave C-1I: native CAD files open the layer picker dialog. */
      if (/\.(dxf|dwg)$/i.test(file.name)) {
        await openCadFile(file);
        return;
      }
      /* Wave SKP-4: SketchUp files import straight into the scene. */
      if (/\.skp$/i.test(file.name)) {
        await openSkpFile(file);
        return;
      }
      try {
        if (/\.3dm$/i.test(file.name) && await tryNative3dm(file)) return;
        const bytes = new Uint8Array(await file.arrayBuffer());
        if (ticket && !ticket.unchanged()) return;
        let result: { meshes: TriMeshData[]; curves: CurveData[] };
        try {
          const { importCadFileBytes } = await import("../core/geometry/cadIoImport");
          if (ticket && !ticket.unchanged()) return;
          result = importCadFileBytes(file.name, bytes);
        } catch (err) {
          if (ticket && !ticket.current()) return;
          if (/\.(step|stp|iges|igs)$/i.test(file.name)) {
            log(
              "error",
              `Import: could not parse ${file.name} in the browser preview. For STEP, import a single file into a writable exact project. IGES needs the desktop app.`,
            );
          } else {
            log(
              "error",
              `Import: ${err instanceof Error ? err.message : `failed to parse ${file.name}.`}`,
            );
          }
          return;
        }
        if (result.meshes.length === 0 && result.curves.length === 0) {
          log(
            "error",
            `Import: no geometry found in ${file.name}. Supported browser formats: .obj/.stl/.ply/.dxf/.gltf/.glb/.svg/.off/.3dm [Rhino: Line, Polyline, Mesh only / 直线、折线、网格；${tomo3dmLabel}] (STEP uses the exact kernel; IGES needs the desktop app).`,
          );
          return;
        }
        const stem = file.name.replace(/\.[^.]*$/, "");
        for (const mesh of result.meshes) {
          if (!mesh.name) mesh.name = stem || "imported";
        }
        handleImportedGeometry(result, file.name);
      } catch {
        if (ticket && !ticket.current()) return;
        log("error", `Import: failed to read ${file.name}.`);
      }
  }

  /* Q-10B: CAD files dropped onto the 3D viewport — routed through the same
     lazy cadIoImport parser as the file-upload handler above. */
  async function onImportDroppedFiles(files: File[], originalCount?: number) {
      const dropped = files ?? [];
      if (dropped.length === 0) return; if(dropped.length===1&&/\.(step|stp)$/i.test(dropped[0].name)){await importStep(dropped[0],captureNativeRhino());return;}
      if (dropped.some(file=>isTomo3DProjectFileName(file.name)) && (dropped.length!==1 || (originalCount??1)!==1)) {
        log("error","Open: drop one project at a time. The current document was not changed.");
        return;
      }
      if(dropped.length===1 && isTomo3DProjectFileName(dropped[0].name)){
        await routeProjectFile(beginOpen(),dropped[0]);return;
      }
      const ticket = dropped.some(file => probesProjectFile(file.name)) ? beginOpen() : undefined;
      const hasGh = dropped.some(file => /\.(gh|ghx)$/i.test(file.name));
      const batchIntent = ticket ?? (hasGh ? beginDocumentIntent() : undefined);
      if (hasGh && dropped.length === 1) {
        await importGrasshopperFile(dropped[0]!, batchIntent);
        return;
      }
      if (dropped.length === 1 && (originalCount ?? 1) === 1 &&
          /\.3dm$/i.test(dropped[0].name) && await tryNative3dm(dropped[0])) return;
      let importCadFileBytes: typeof import("../core/geometry/cadIoImport").importCadFileBytes;
      try {
        ({ importCadFileBytes } = await import("../core/geometry/cadIoImport"));
      } catch {
        if (batchIntent && !batchIntent.current()) return;
        log("error", "Import: CAD importer failed to load.");
        return;
      }
      if (hasGh && batchIntent && !batchIntent.unchanged()) return;
      const cadDrops = dropped.filter(f => /\.(dxf|dwg)$/i.test(f.name));
      const ghDrops = dropped.filter(f => /\.(gh|ghx)$/i.test(f.name));
      if (cadDrops.length > 1) {
        log("info", `Import: ${cadDrops.length} CAD files dropped; opening ${cadDrops[0]!.name} only. Import additional DXF/DWG files one at a time.`);
      }
      if (ghDrops.length > 1) {
        log("info", `Import: ${ghDrops.length} Grasshopper files dropped; loading ${ghDrops[0]!.name} only.`);
      }
      const orderedDrops = [
        ...dropped.filter(f => !/\.(dxf|dwg|gh|ghx)$/i.test(f.name)),
        ...(ghDrops[0] ? [ghDrops[0]] : []),
        ...(cadDrops[0] ? [cadDrops[0]] : []),
      ];
      for (const file of orderedDrops) {
        if (batchIntent && !batchIntent.current()) return;
        try {
          if (/\.3dm$/i.test(file.name) && await tryNative3dm(file)) continue;
          if (/\.(step|stp)$/i.test(file.name)){await importStep(file,captureNativeRhino());continue;}
          if (/\.ifc$/i.test(file.name)&&importIfc){await importIfc(file,captureNativeRhino());continue;}
          if (/\.(jpe?g|png)$/i.test(file.name)) {
            await importReferenceImage(file);
            continue;
          }
          /* Q-23B: dropped Grasshopper files load into the Blueprint editor. */
          if (/\.(gh|ghx)$/i.test(file.name)) {
            await importGrasshopperFile(file, batchIntent);
            continue;
          }
          /* Wave C-1I: native CAD files open the layer picker dialog. */
          if (/\.(dxf|dwg)$/i.test(file.name)) {
            await openCadFile(file);
            continue;
          }
          /* Wave SKP-4: dropped SketchUp files import straight into the scene. */
          if (/\.skp$/i.test(file.name)) {
            await openSkpFile(file);
            continue;
          }
          /* Q-16B: dropped project files restore the full document. */
          if (ticket && /\.json$/i.test(file.name) && await routeProjectFile(ticket, file, true)) continue;
          const bytes = new Uint8Array(await file.arrayBuffer());
          if (batchIntent && !batchIntent.current()) return;
          const result = importCadFileBytes(file.name, bytes);
          if (result.meshes.length === 0 && result.curves.length === 0) {
            log(
              "error",
              `Import: no geometry found in dropped file ${file.name}. Supported formats: .obj/.stl/.ply/.dxf/.gltf/.glb/.svg/.off/.3dm [${tomo3dmLabel}].`,
            );
            continue;
          }
          const stem = file.name.replace(/\.[^.]*$/, "");
          for (const mesh of result.meshes) {
            if (!mesh.name) mesh.name = stem || "imported";
          }
          handleImportedGeometry(result, file.name);
        } catch (err) {
          if (batchIntent && !batchIntent.current()) return;
          log(
            "error",
            `Import: ${err instanceof Error ? err.message : `failed to parse dropped file ${file.name}.`}`,
          );
        }
      }
  }

  async function onOpenProjectFile(e:ChangeEvent<HTMLInputElement>) {
      const file = e.target.files?.[0];
      e.target.value = "";
      if (!file) return;
      /* Q-23B: a Grasshopper file picked here loads into the Blueprint editor. */
      if (/\.(gh|ghx)$/i.test(file.name)) {
        await importGrasshopperFile(file);
        return;
      }
      await routeProjectFile(beginOpen(), file);
  }

  return {onImportFile,onImportDroppedFiles,onOpenProjectFile};
}
