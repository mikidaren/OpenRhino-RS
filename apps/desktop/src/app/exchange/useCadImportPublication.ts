import { allocateCadIds } from "../../cad/allocateCadIds";
import { decodeDxfImport } from "../../cad/decodeDxfImport";
import { importArrival } from "../../cad/importArrival";
import { certifyPackedMixedDxf } from "../../cad/packedMixedDxfReceipt";
import { finishRetainedChooser } from "../../cad/retainedChooserState";
import { retainedImportBounds } from "../../cad/retainedImportBounds";
import { packedCadProofImport } from "../../viewport/packedCadViewportProof";
import { captureCadDrawingBatch } from "../aiDrawingEvidence";
import { useCallback } from "react";
import type { CalibrationImportConfirmation, PendingCadCalibrationImport } from "../../cad/pendingCadCalibrationImport";
import type { CadImportOptions, CadParsedDocument, CadSceneImportResult } from "../../cad/tomoCad";
import type { MixedCadImportConfirmation } from "../../components/CadImportModal";
import type { Tomo3DProjectFile } from "../../core/projectIO";
import type { ExchangePorts } from "./exchangePorts";

type CadImportPublicationPorts = Pick<ExchangePorts,
  "rhinoOptionsRef" | "allMeshesNow" | "deletedMeshIdsRef" | "sceneCurvesRef" | "annotationsRef" |
  "groupsRef" | "blocksRef" | "blockInstancesRef" | "setCadImportModalState" | "log" | "layersRef" |
  "mixedPackedDxfEnabled" | "sceneMeshesRef" | "documentStore" | "exactRegistry" |
  "drawingSheetFiles" | "commit" | "mixedDxfProof" | "packedDxfProofEnabled" |
  "packedDxfProofSession" | "aiCadBatch" | "closeCadImport" | "finishImport" |
  "cadImportModalState" | "retainedCadClaim" | "retainedDxfEnabled"
>;

export function useCadImportPublication({
  rhinoOptionsRef, allMeshesNow, deletedMeshIdsRef, sceneCurvesRef, annotationsRef, groupsRef,
  blocksRef, blockInstancesRef, setCadImportModalState, log, layersRef, mixedPackedDxfEnabled,
  sceneMeshesRef, documentStore, exactRegistry, drawingSheetFiles, commit, mixedDxfProof,
  packedDxfProofEnabled, packedDxfProofSession, aiCadBatch, closeCadImport, finishImport,
  cadImportModalState, retainedCadClaim, retainedDxfEnabled,
}: CadImportPublicationPorts) {
  const publishCadImport = useCallback(
    (converted:CadSceneImportResult,{
      parsedDoc,fileName,options,retain=false,pilot=false,assets,retainedBounds=null,paperRecords=0,measure,mixedSnapCurrent,sheetFileClaim,
    }:{
      parsedDoc:CadParsedDocument; fileName:string; options:CadImportOptions;
      retain?:boolean; pilot?:boolean;
      assets?:NonNullable<Tomo3DProjectFile["cadLineReferences"]>;
      retainedBounds?:ReturnType<typeof importArrival>["bounds"]; paperRecords?:number;
      sheetFileClaim?:object;
      measure?:{kind:"line"|"mixed";rawLength:number;knownMetres:number;metresPerRawUnit:number};
      mixedSnapCurrent?:()=>boolean;
    }):boolean=>{
      const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
      const meshes=allMeshesNow();
      const res = allocateCadIds(converted, [
        ...meshes.map(m => m.id), ...deletedMeshIdsRef.current,
        ...sceneCurvesRef.current.map(c => c.id), ...annotationsRef.current.map(a => a.id),
        ...groupsRef.current.flatMap(g => g.ids),
        ...blockInstancesRef.current.flatMap(b => [b.id, ...b.objectIds]),
      ]);
      if (!assets && !res.meshes.length && !res.curves.length && !res.annotations.length) {
        const problem = res.skippedMInsert ? zh
          ? "ImportCAD：已跳过不支持的阵列块，所选图层无可导入对象。工程未修改。"
          : "ImportCAD: Skipped MINSERT array blocks; no supported objects on the chosen layers. No changes made."
          : zh ? "ImportCAD：所选图层无可导入对象。" : "ImportCAD: no supported objects on the chosen layers.";
        if (res.skippedMInsert) setCadImportModalState(prev => prev?.parsedDoc === parsedDoc ? {...prev, conversionProblem: problem} : prev);
        log("info", problem);
        return false;
      }
      /* Register every imported CAD layer with its real AutoCAD ACI RGB
         color, preserving existing layers and avoiding duplicates. */
      const mergedLayers = [...layersRef.current];
      for (const cadLayer of res.layers) {
        const name = cadLayer.name || "0";
        if (!mergedLayers.some((l) => l.name.toLowerCase() === name.toLowerCase())) {
          mergedLayers.push({ name, color: cadLayer.rgb });
        }
      }
      const arrival = importArrival(res, mergedLayers);
      // Certify only an ordinary audited import to an empty editable scene.
      // Calibration/retained measures cannot gain packed snap authority here.
      const mixedReceipt=mixedPackedDxfEnabled&&!retain&&!assets&&!measure&&!pilot&&
          mixedSnapCurrent?.()&&!sceneCurvesRef.current.length&&!sceneMeshesRef.current.length&&
          !annotationsRef.current.length&&!documentStore.getSnapshot().cadLineReferences.length&&!exactRegistry.current
        ? certifyPackedMixedDxf(fileName,parsedDoc,res,"1",options):null;
      // Review may bind this exact source only after this successful append.
      // Capturing the File reference does not read or analyze it.
      const bindSheet=!retain && !pilot ? drawingSheetFiles.prepareAdoption(sheetFileClaim) : null;
      // Merge imported block definitions, block instances, and named groups (avoiding name collisions).
      const existingBlocks = blocksRef?.current ?? [];
      const nextBlocks = [...existingBlocks];
      const blockRename = new Map<string, string>();
      if (res.importedBlocks?.length) {
        const usedNames = new Set(existingBlocks.map((b) => b.name.toLowerCase()));
        for (const def of res.importedBlocks) {
          let name = def.name || "Block";
          for (let n = 2; usedNames.has(name.toLowerCase()); n++) name = `${def.name} (${n})`;
          usedNames.add(name.toLowerCase());
          blockRename.set(def.name, name);
          nextBlocks.push(name === def.name ? def : { ...def, name });
        }
      }
      const nextBlockInstances = res.importedBlockInstances?.length
        ? [
            ...blockInstancesRef.current,
            ...res.importedBlockInstances.map((inst) => ({
              ...inst,
              blockName: blockRename.get(inst.blockName) ?? inst.blockName,
            })),
          ]
        : undefined;
      const nextGroups = res.importedGroups?.length
        ? (() => {
            const out = [...groupsRef.current];
            const usedNames = new Set(out.map((g) => g.name.trim().toLowerCase()));
            for (const grp of res.importedGroups!) {
              const base = grp.name.trim() || "Group";
              let name = base;
              for (let n = 2; usedNames.has(name.toLowerCase()); n++) name = `${base} (${n})`;
              usedNames.add(name.toLowerCase());
              out.push({ name, ids: grp.ids, memberIds: grp.ids });
            }
            return out;
          })()
        : undefined;
      // All newly imported geometry, annotations, blocks, and groups share one document transaction.
      if (!commit({
        ...(assets ? {cadLineReferences:assets} : {}),
        layers: mergedLayers,
        sceneMeshes: [...sceneMeshesRef.current, ...res.meshes],
        sceneCurves: mixedReceipt ? res.curves : [...sceneCurvesRef.current, ...res.curves],
        ...(res.annotations.length ? {annotations:[...annotationsRef.current, ...res.annotations]} : {}),
        ...(res.importedBlocks?.length ? { blocks: nextBlocks } : {}),
        ...(nextBlockInstances ? { blockInstances: nextBlockInstances } : {}),
        ...(nextGroups ? { groups: nextGroups } : {}),
        selectedMeshIds: arrival.selectedMeshIds, selectedCurveIds: arrival.selectedCurveIds,
      })) return false;
      if(mixedPackedDxfEnabled)mixedDxfProof.current=mixedReceipt&&sceneCurvesRef.current===mixedReceipt.curves
        ? {session:documentStore.session,receipt:mixedReceipt}:null;
      if(packedDxfProofEnabled)packedDxfProofSession.current=!retain&&!measure&&!pilot&&
          packedCadProofImport(fileName,parsedDoc.entityBreakdown,res)
        ? documentStore.session : null;
      bindSheet?.();
      // Pass the original options, not the calibrated transform or witness:
      // an undeclared DXF still enters the ordinary AI "unverified" branch.
      aiCadBatch.current = !retain && !pilot
        ? captureCadDrawingBatch(documentStore.session,fileName,parsedDoc,options,res) : null;
      closeCadImport();
      finishImport({...arrival,bounds:retainedImportBounds(retainedBounds,arrival.bounds)});
      if (measure) {
        const {rawLength,knownMetres,metresPerRawUnit}=measure;
        const pretty=(n:number)=>Number(n.toPrecision(8));
        log("info",zh
          ? `校准：原始跨度 ${pretty(rawLength)} = 已知 ${pretty(knownMetres)} m，比例 ${pretty(metresPerRawUnit)} m/原始单位。${measure.kind==="mixed"?"仅应用于本次核验通过的直线、圆弧和文字":"仅应用于此次导入的直线"}，保留原点；原图单位仍未声明。`
          : `Calibration: raw span ${pretty(rawLength)} = known ${pretty(knownMetres)} m at ${pretty(metresPerRawUnit)} m/raw unit. ${measure.kind==="mixed"?"Verified incoming lines, arcs, and text only":"Incoming lines only"}; source origin preserved and file units remain undeclared.`);
      }
      if (assets) {
        const count=assets[assets.length-1]?.reference.placements.length ?? 0;
        if (paperRecords) log("info",zh ? `DXF 引用：已跳过 ${paperRecords} 条布局空间记录。`
          : `DXF reference: skipped ${paperRecords} paper-space records.`);
        log("info",zh
          ? `DXF 引用：已保留 ${count} 个只读块参照，原坐标不变。SelLast 仅选择可编辑对象。`
          : `DXF reference: retained ${count} read-only block placements at source coordinates. SelLast selects editable objects only.`);
      }
      if (!retain && options.centerToOrigin && parsedDoc.entityBreakdown.INSERT) {
        const offset = res.originOffset.map(value => value * res.stats.scaleApplied);
        log("info", rhinoOptionsRef.current.appearance.language === "zh-CN"
          ? `ImportCAD：按块展开后的全图范围减去 (${offset.join(", ")}) m。`
          : `ImportCAD: subtracted offset (${offset.join(", ")}) m using all model layers after expanding blocks.`);
      }
      const pickCount = arrival.selectedMeshIds.length + arrival.selectedCurveIds.length;
      const blkCount = res.importedBlockInstances?.length ?? 0;
      const grpCount = res.importedGroups?.length ?? 0;
      const partial = res.skippedMInsert ? zh
        ? "部分导入：已跳过不支持的阵列块。"
        : "Partial import: Skipped MINSERT array blocks. " : "";
      log(
        "result",
        zh
          ? `ImportCAD：${partial}已导入 ${res.stats.curves} 条曲线、${res.stats.meshes} 个网格、${res.stats.annotations} 个标注${blkCount ? `、${blkCount} 个图块` : ""}${grpCount ? `、${grpCount} 个组` : ""}。SelLast 可重选本批 ${pickCount} 个网格和曲线。`
          : `ImportCAD: ${partial}imported ${res.stats.curves} curves, ${res.stats.meshes} meshes, ${res.stats.annotations} annotations${blkCount ? `, ${blkCount} block(s)` : ""}${grpCount ? `, ${grpCount} group(s)` : ""} across ${res.stats.layers} CAD layers. SelLast: ${pickCount} selectable meshes/curves.`,
      );
      return true;
    },
    [allMeshesNow, closeCadImport, commit, documentStore, finishImport, log, packedDxfProofEnabled, mixedPackedDxfEnabled,drawingSheetFiles],
  );

  const handleConfirmCadImport = useCallback(
    async (options: CadImportOptions, retain=false, calibrationDraft?:CalibrationImportConfirmation) => {
      if (!cadImportModalState?.parsedDoc || retainedCadClaim.current) return;
      if (cadImportModalState.pilot && (!cadImportModalState.pilot.current() || exactRegistry.current)) {
        log("error","ImportCAD: document changed. Choose the DWG again.");
        return;
      }
      const { parsedDoc, convert, retainedSource, calibration } = cadImportModalState;
      let converted: ReturnType<typeof convert>;
      let verifiedCalibration:Awaited<ReturnType<PendingCadCalibrationImport["validate"]>>|undefined;
      let assets: NonNullable<Tomo3DProjectFile["cadLineReferences"]> | undefined;
      let retainedBounds: ReturnType<typeof importArrival>["bounds"]=null;
      const zh = rhinoOptionsRef.current.appearance.language === "zh-CN";
      const restart=zh ? "工程已改变。重新选择 DXF 文件以继续。" : "The project changed. Reopen the DXF to continue.";
      let paperRecords=0;
      if(calibrationDraft){
        if(retain || !calibration || !calibrationDraft.current()) return;
        const claim={};
        retainedCadClaim.current=claim;
        try {
          verifiedCalibration=await calibration.validate(calibrationDraft.request,options);
          if(retainedCadClaim.current!==claim || !calibrationDraft.current()) return;
          if(!calibration.current()) throw Error("CAD_CALIBRATION_EXPIRED");
        } catch {
          if(retainedCadClaim.current!==claim) return;
          const problem=zh ? "此校准草稿已失效，或不能用于所选几何。未导入；请重新打开 DXF 并核对端点。"
            : "This calibration is stale or does not match the selected geometry. Nothing was imported. Reopen the DXF and check the endpoints.";
          setCadImportModalState(prev=>prev?.calibration===calibration ? {...prev,conversionProblem:problem} : prev);
          log("error",problem);
          return;
        } finally {
          if(retainedCadClaim.current===claim) retainedCadClaim.current=null;
        }
      }

      if (retain) {
        if (!retainedDxfEnabled || !retainedSource) return;
        if (!retainedSource.current() || exactRegistry.current) {
          setCadImportModalState(prev=>prev?.retainedSource===retainedSource ? {...prev,retainedProblem:restart} : prev);
          log("info",restart);
          return;
        }
        const claim={};
        retainedCadClaim.current=claim;
        const current=()=>retainedCadClaim.current===claim && retainedSource.current() && !exactRegistry.current;
        setCadImportModalState(prev => prev?.retainedSource===retainedSource
          ? {...prev,retainedBusy:true,retainedProblem:undefined} : prev);
        try {
          const [{stageRetainedDxfImport,appendRetainedDxfAsset},bytes]=await Promise.all([
            import("../../cad/stageRetainedDxfImport"),retainedSource.file.arrayBuffer(),
          ]);
          if (!current()) return;
          const stage=stageRetainedDxfImport(decodeDxfImport(new Uint8Array(bytes)),{...options,centerToOrigin:false});
          if (stage.kind!=="ready") throw Error(stage.reason);
          assets=appendRetainedDxfAsset(documentStore.getSnapshot().cadLineReferences,{
            id:"dxfref-"+crypto.randomUUID(),name:retainedSource.file.name,reference:stage.reference,
          });
          retainedBounds=stage.bounds;
          paperRecords=stage.report.paperRecords;
          converted=stage.editable;
          if (!current()) return;
        } catch(error) {
          if (!current()) return;
          const reason=error instanceof Error && error.message === "mixed-model";
          const problem=zh
            ? reason ? "DXF 参照：源图中含试点暂不支持的图元（可能在未勾选的图层）。工程未修改，可按原选项普通导入。"
              : "DXF 引用：无法保留所选内容为只读引用。工程未修改，可按原选项普通导入。"
            : reason ? "DXF reference: the source drawing contains entities outside this pilot, possibly on unchecked layers. Nothing was changed. Use standard import with the same choices."
              : "DXF reference: the selected content cannot be kept as a read-only reference. Nothing was changed. Use standard import with the same choices.";
          setCadImportModalState(prev => prev?.retainedSource===retainedSource ? {...prev,retainedProblem:problem} : prev);
          log("info",problem);
          return;
        } finally {
          const expired=!retainedSource.current() || !!exactRegistry.current;
          if (retainedCadClaim.current===claim) retainedCadClaim.current=null;
          setCadImportModalState(prev=>finishRetainedChooser(prev,retainedSource,expired ? restart : undefined));
        }
      } else try {
        converted=convert(parsedDoc,verifiedCalibration?.options??options);
        if(verifiedCalibration && !verifiedCalibration.verify(converted)) throw Error("CAD_CALIBRATION_RESULT");
      } catch(error) {
        const limited=error instanceof Error && error.message==="CAD_INSERT_BUDGET_EXCEEDED";
        const problem=zh
          ? limited ? "ImportCAD：块展开超出安全上限，工程未修改。请将图纸拆分后重新导入。" : "ImportCAD：无法转换图纸，工程未修改。"
          : limited ? "ImportCAD: block expansion exceeded the limit. No changes made. Split the drawing and try again." : "ImportCAD: conversion failed. No changes made.";
        setCadImportModalState(prev=>prev?.parsedDoc===parsedDoc?{...prev,conversionProblem:problem}:prev);
        log("error",problem);
        return;
      }
      publishCadImport(converted,{
        parsedDoc,fileName:cadImportModalState.fileName,options,retain,pilot:!!cadImportModalState.pilot,
        assets,retainedBounds,paperRecords,mixedSnapCurrent:cadImportModalState.mixedSnapCurrent,
        sheetFileClaim:cadImportModalState.sheetFileClaim,
        ...(verifiedCalibration ? {measure:{kind:"line",...verifiedCalibration.measure}} : {}),
      });
    },
    [cadImportModalState, documentStore, log, publishCadImport, retainedDxfEnabled],
  );

  const handleConfirmMixedCadImport=useCallback(async (options:CadImportOptions,confirmation:MixedCadImportConfirmation)=>{
    const state=cadImportModalState, mixed=state?.mixedCalibration;
    if(!mixed || !state.parsedDoc || !mixed.current() || !confirmation.current() || retainedCadClaim.current ||
      options.unitScaleOverride!==undefined || options.centerToOrigin) return;
    const layers=new Set(options.includeLayers);
    if(layers.size!==mixed.summary.layers.length || mixed.summary.layers.some(l=>!layers.has(l.name))) return;
    const {parsedDoc,fileName}=state, {review}=confirmation;
    if(review.counts.LINE!==mixed.summary.counts.LINE || review.counts.ARC!==mixed.summary.counts.ARC ||
      review.counts.TEXT!==mixed.summary.counts.TEXT) return;
    const claim={};
    const current=()=>retainedCadClaim.current===claim && mixed.current() && confirmation.current();
    retainedCadClaim.current=claim;
    setCadImportModalState(prev=>prev?.mixedCalibration===mixed ? {...prev,mixedCalibrationBusy:true,conversionProblem:undefined} : prev);
    try {
      const success=await mixed.session.adopt(review.receipt,result=>{
        if(!current() || result.stats.scaleApplied!==review.metresPerRawUnit || result.meshes.length ||
          result.curves.length!==review.counts.LINE+review.counts.ARC || result.annotations.length!==review.counts.TEXT)
          return false;
        return publishCadImport(result,{parsedDoc,fileName,options,sheetFileClaim:state.sheetFileClaim,measure:{kind:"mixed",
          rawLength:review.rawLength,knownMetres:review.knownMetres,metresPerRawUnit:review.metresPerRawUnit}});
      });
      if(!success && current()) throw Error("CAD_MIXED_NOT_COMMITTED");
    }catch{
      if(!current()) return;
      const problem=rhinoOptionsRef.current.appearance.language==="zh-CN"
        ? "混合校准未提交，工程未修改。请重新打开 DXF 核验并导入。"
        : "Calibrated import was not committed. The document is unchanged. Reopen the DXF to review and import.";
      setCadImportModalState(prev=>prev?.mixedCalibration===mixed ? {...prev,conversionProblem:problem} : prev);
      log("error",problem);
    }finally{
      if(retainedCadClaim.current===claim){
        retainedCadClaim.current=null;
        setCadImportModalState(prev=>prev?.mixedCalibration===mixed ? {...prev,mixedCalibrationBusy:false} : prev);
      }
    }
  },[cadImportModalState,log,publishCadImport]);
  return { handleConfirmCadImport, handleConfirmMixedCadImport };
}
