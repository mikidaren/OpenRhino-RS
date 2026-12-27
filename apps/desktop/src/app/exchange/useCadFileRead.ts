import { DXF_ENCODING_ERROR, decodeDxfImport, dxfEncodingGuidance } from "../../cad/decodeDxfImport";
import { mayRouteMixedCadImport } from "../../cad/mixedCadImportRoute";
import { readCadSource } from "../../cad/readCadSource";
import { readDxf } from "../../cad/readDxf";
import { useCallback } from "react";
import type { MixedCadWorkerSession } from "../../cad/mixedCadWorkerClient";
import type { CadParsedDocument } from "../../cad/tomoCad";
import type { MixedCadImportLane } from "../../components/CadImportModal";
import type { ExchangePorts } from "./exchangePorts";

type CadFileReadPorts = Pick<ExchangePorts,
  "automaticSheetReadout" | "drawingSheetFiles" | "aiCadBatch" | "cadRead" | "retainedCadClaim" |
  "setCadImportModalState" | "isTauri" | "documentStore" | "graphRef" | "closeCadImport" | "lang"
  | "log" | "exactRegistry" | "mixedPackedDxfEnabled" | "retainedDxfEnabled"
>;

export function useCadFileRead({
  automaticSheetReadout, drawingSheetFiles, aiCadBatch, cadRead, retainedCadClaim,
  setCadImportModalState, isTauri, documentStore, graphRef, closeCadImport, lang, log,
  exactRegistry, mixedPackedDxfEnabled, retainedDxfEnabled,
  captureExactDxfIntent,
}: CadFileReadPorts & {captureExactDxfIntent?:()=>()=>boolean}) {
  /* ---------------- Wave C-1I: native AutoCAD DXF/DWG import/export ---------------- */
  const openCadFile = useCallback(
    async (file: File) => {
      if(automaticSheetReadout) drawingSheetFiles.invalidate();
      aiCadBatch.current=null;
      cadRead.current?.abort();
      retainedCadClaim.current=null;
      const reader = new AbortController();
      cadRead.current = reader;
      setCadImportModalState(null);
      const pilot = import.meta.env.VITE_COMMUNITY_DWG_LINES === "1" && !isTauri;
      const {session, revision, marker} = documentStore;
      const graph = graphRef.current;
      const exactDxfIntent=/\.dxf$/i.test(file.name)?captureExactDxfIntent?.():undefined;
      const current = () => !reader.signal.aborted && cadRead.current === reader &&
        documentStore.session === session && documentStore.revision === revision &&
        documentStore.marker === marker && graphRef.current === graph;
      const cancel = (e: KeyboardEvent) => {
        if (e.key !== "Escape" || cadRead.current !== reader) return;
        e.stopPropagation();
        closeCadImport();
      };
      if (pilot && /\.dwg$/i.test(file.name)) window.addEventListener("keydown", cancel, true);
      let convertForReadProblem: typeof import("../../cad/tomoCad").cadDocumentToScene | undefined;
      try {
        const [source, { inspectDwgBytes, parseDxfText, cadDocumentToScene: convert }] =
          await Promise.all([readCadSource(file), import("../../cad/tomoCad")]);
        convertForReadProblem = convert;
        if (reader.signal.aborted) return;
        const buffer = source.initial;
        const bytes = new Uint8Array(buffer);
        const dwgInfo = inspectDwgBytes(bytes);
        if (dwgInfo.isDwg || source.namedDwg) {
          if (!dwgInfo.isDwg) {
            const prefix = new TextDecoder().decode(bytes.subarray(0, 8192));
            const looksLikeDxf = /(?:^|\n)[ \t]*0[ \t]*\r?\n[ \t]*SECTION[ \t]*\r?\n[ \t]*2[ \t]*\r?\n/i.test(prefix);
            dwgInfo.hintZh = looksLikeDxf ? "文件扩展名为 .dwg，内容却像 DXF 文本。请核对原文件格式。" : "无法识别 DWG 文件头。请检查文件是否完整、格式是否正确。";
            dwgInfo.hintEn = looksLikeDxf ? "The .dwg extension does not match the apparent DXF text. Check the original file format." : "Unrecognized DWG header. Check the file format and whether the file is complete.";
            setCadImportModalState({ convert, fileName: file.name, parsedDoc: null, dwgInfo });
            log("info", `ImportCAD: ${file.name} — ${dwgInfo.hintEn} No geometry imported.`);
            return;
          }
          if (!current()) return;
          setCadImportModalState({ convert, fileName: file.name, parsedDoc: null, dwgInfo, reading: reader, dwgReading: true });
          window.addEventListener("keydown", cancel, true);
          const payload = await source.readDwgBytes(current);
          if (!current()) {
            if (cadRead.current === reader) closeCadImport();
            return;
          }
          if (!payload) {
            setCadImportModalState({ convert, fileName: file.name, parsedDoc: null, dwgInfo });
            log("info", `ImportCAD: ${file.name} — DWG header ${dwgInfo.versionCode}. File too short or oversized for native parsing.`);
            return;
          }
          const dwgBytes = new Uint8Array(payload);
          const { readDwgWithBestEngine, loadSavedDwgConverterPath, saveDwgConverterPath } = await import("../../cad/readDwg");
          const makeRetry = (currentDwgInfo: typeof dwgInfo | null) =>
            isTauri
              ? async (customPath?: string) => {
                  const chosen = customPath?.trim() || loadSavedDwgConverterPath();
                  if (customPath !== undefined) saveDwgConverterPath(customPath);
                  setCadImportModalState((prev) =>
                    prev?.fileName === file.name && prev.dwgSession
                      ? { ...prev, dwgSession: { ...prev.dwgSession, busyConverter: true, converterError: undefined } }
                      : prev,
                  );
                  const retryRes = await readDwgWithBestEngine(dwgBytes, {
                    isTauri: true,
                    converterPath: chosen,
                    preferConverter: true,
                  });
                  if (!current()) return;
                  if (retryRes.ok) {
                    setCadImportModalState({
                      convert,
                      fileName: file.name,
                      parsedDoc: retryRes.doc,
                      dwgInfo: null,
                      dwgSession: {
                        bytes: dwgBytes,
                        engine: retryRes.engine,
                        converterName: retryRes.converterName,
                        detectedConverters: retryRes.detectedConverters,
                        onRetryConverter: makeRetry(null),
                      },
                    });
                    log(
                      "info",
                      `ImportCAD: parsed ${file.name} via ${retryRes.converterName || "converter"} — ${retryRes.doc.entityCount} entities across ${retryRes.doc.layers.length} layer(s).`,
                    );
                  } else {
                    setCadImportModalState((prev) =>
                      prev?.fileName === file.name
                        ? {
                            ...prev,
                            dwgInfo: prev.dwgInfo ?? currentDwgInfo,
                            dwgSession: prev.dwgSession
                              ? {
                                  ...prev.dwgSession,
                                  busyConverter: false,
                                  converterError: retryRes.error,
                                  detectedConverters: retryRes.detectedConverters,
                                }
                              : undefined,
                          }
                        : prev,
                    );
                    log("error", `ImportCAD: ${retryRes.error}`);
                  }
                }
              : undefined;
          const result = await readDwgWithBestEngine(dwgBytes, {
            isTauri,
            converterPath: loadSavedDwgConverterPath(),
          });
          if (!current()) {
            if (cadRead.current === reader) closeCadImport();
            return;
          }
          if (result.ok) {
            setCadImportModalState({
              convert,
              fileName: file.name,
              parsedDoc: result.doc,
              dwgInfo: null,
              dwgSession: {
                bytes: dwgBytes,
                engine: result.engine,
                converterName: result.converterName,
                detectedConverters: result.detectedConverters,
                onRetryConverter: makeRetry(dwgInfo),
              },
            });
            const via = result.engine === "converter" ? (result.converterName || "converter") : "native Rust";
            log(
              "info",
              `ImportCAD: parsed ${file.name} via ${via} — ${result.doc.entityCount} entities across ${result.doc.layers.length} layer(s).`,
            );
          } else {
            setCadImportModalState({
              convert,
              fileName: file.name,
              parsedDoc: null,
              dwgInfo,
              dwgSession: {
                bytes: dwgBytes,
                detectedConverters: result.detectedConverters,
                nativeError: result.error,
                onRetryConverter: makeRetry(dwgInfo),
              },
            });
            log("info", `ImportCAD: ${file.name} — ${result.error}`);
          }
          return;
        }
        const canCalibrate=()=>current() && !exactRegistry.current;
        let mixedWorker:MixedCadWorkerSession|undefined;
        if(typeof Worker!=="undefined" && /\.dxf$/i.test(file.name) && canCalibrate() && mayRouteMixedCadImport(bytes)){
          const {startMixedCadWorker}=await import("../../cad/mixedCadWorkerClient");
          if(!canCalibrate()) return;
          try{
            mixedWorker=startMixedCadWorker(buffer,{sourceRevision:revision,signal:reader.signal,isCurrent:canCalibrate});
            const stop=documentStore.subscribe(()=>{
              if(!canCalibrate()){mixedWorker?.close();stop();}
            });
            reader.signal.addEventListener("abort",stop,{once:true});
          }catch(error){
            // A failure before transfer leaves the ordinary input valid. If
            // the worker already owns the bytes, do not reopen or decode them.
            if (!buffer.byteLength) throw error;
          }
        }
        // Unitless LINE + ARC/TEXT keeps the single-owner calibration worker.
        // The audited snap reader is only a fallback on its own (second) opt-in.
        const auditMixed=mixedPackedDxfEnabled&&/\.dxf$/i.test(file.name)&&typeof Worker!=="undefined";
        const background=mixedWorker || ((auditMixed || buffer.byteLength>=1024*1024) && typeof Worker!=="undefined");
        if(background){
          setCadImportModalState({convert,fileName:file.name,parsedDoc:null,dwgInfo:null,reading:reader});
          if(mixedWorker) window.addEventListener("keydown",cancel,true);
        }
        const parsedDoc=mixedWorker ? await mixedWorker.standardDocument
          : background ? await readDxf(buffer,reader.signal,auditMixed) : parseDxfText(decodeDxfImport(bytes));
        let mixedCalibration:MixedCadImportLane|undefined;
        if(mixedWorker){
          const mixedEligibility=await mixedWorker.ready;
          if(mixedEligibility.eligible && mixedEligibility.summary.counts.LINE>0 &&
            (mixedEligibility.summary.counts.ARC>0 || mixedEligibility.summary.counts.TEXT>0)){
            mixedCalibration={session:mixedWorker,summary:mixedEligibility.summary,current:canCalibrate};
          }else mixedWorker.close();
        }
        if (!current()) {
          if (cadRead.current===reader) closeCadImport();
          return;
        }
        const calibration=!mixedWorker && parsedDoc.insunits===0 && canCalibrate()
          ? (await import("../../cad/pendingCadCalibrationImport")).createPendingCadCalibrationImport(file,parsedDoc,canCalibrate)
          : null;
        if (!current()) {
          if (cadRead.current===reader) closeCadImport();
          return;
        }
        const sheetFileClaim=automaticSheetReadout ? drawingSheetFiles.begin(file) : null;
        setCadImportModalState({ convert, fileName: file.name, parsedDoc, dwgInfo: null,
          ...(exactDxfIntent?{exactDxfSource:{file,current:()=>current()&&exactDxfIntent()}}:{}),
          ...(auditMixed&&parsedDoc.mixedSnapInventory ? {mixedSnapCurrent:current}:{}),
          ...(sheetFileClaim ? {sheetFileClaim} : {}),
          ...(calibration ? {calibration} : {}),
          ...(mixedCalibration ? {mixedCalibration} : {}),
          ...(mixedWorker && !mixedCalibration ? {mixedCalibrationUnavailable:true} : {}),
          ...(retainedDxfEnabled ? {retainedSource:{file,current}} : {}),
        });
        log(
          "info",
          `ImportCAD: parsed ${file.name} — ${parsedDoc.entityCount} entities across ${parsedDoc.layers.length} layer(s).`,
        );
      } catch (error) {
        if (reader.signal.aborted) return;
        if (error instanceof Error && error.message === DXF_ENCODING_ERROR) {
          if (!current()) {
            if (cadRead.current === reader) closeCadImport();
            return;
          }
          const readProblem = dxfEncodingGuidance(lang === "zh-CN");
          if (convertForReadProblem) setCadImportModalState({ convert: convertForReadProblem, fileName: file.name, parsedDoc: null, dwgInfo: null, readProblem });
          log("error", `ImportCAD: ${file.name} · ${readProblem}`);
        } else {
          setCadImportModalState(null);
          log("error", `ImportCAD: failed to read ${file.name}.`);
        }
      }
      finally { window.removeEventListener("keydown", cancel, true); }
    },
    [captureExactDxfIntent,log, documentStore, closeCadImport, isTauri, lang, retainedDxfEnabled,mixedPackedDxfEnabled,automaticSheetReadout,drawingSheetFiles],
  );
  return { openCadFile };
}
