import { lazy, Suspense } from "react";
import type { ChangeEvent, Ref } from "react";
import type { AppLanguage } from "../../i18n";
import { stopViewportToolKeys } from "../../components/stopViewportToolKeys";
import type { CadImportState } from "./exchangePorts";
import type { useCadImportPublication } from "./useCadImportPublication";

const CadImportModal = lazy(() => import("../../components/CadImportModal"));

type CadControlProps = ReturnType<typeof useCadImportPublication> & {
  exactDxfFlow?:import("./exactDxfReview").DxfReviewFlow;
  cadFileInputRef: Ref<HTMLInputElement>;
  openCadFile: (file: File) => Promise<void>;
  cadImportModalState: CadImportState | null;
  cadRead: {readonly current: AbortController | null};
  lang: AppLanguage;
  closeCadImport: () => void;
};
export function CadImportControls({
  cadFileInputRef, openCadFile, cadImportModalState, cadRead, lang, closeCadImport,
  handleConfirmCadImport, handleConfirmMixedCadImport, exactDxfFlow,
}: CadControlProps) {
  return (
    <>
      <input
        ref={cadFileInputRef}
        type="file"
        accept=".dxf,.dwg"
        aria-label="Import CAD .dxf or .dwg file"
        style={{ display: "none" }}
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (file) void openCadFile(file);
        }}
      />
      {cadImportModalState?.reading ? (
        <div className="cad-reading">
          <span role="status" title={cadImportModalState.fileName}>
            {cadImportModalState.dwgReading
              ? (lang === "zh-CN" ? "正在解析 DWG…" : "Reading DWG…")
              : cadImportModalState.pilot
              ? (lang === "zh-CN" ? "本地 DWG 线条试验 · 正在检查…" : "Local DWG line pilot · Checking…")
              : (lang === "zh-CN" ? "正在解析 DXF…" : "Reading DXF…")} <bdi>{cadImportModalState.fileName}</bdi>
          </span>
          <button
            type="button"
            onKeyDown={stopViewportToolKeys}
            onClick={() => {
              if (cadRead.current === cadImportModalState.reading) closeCadImport();
            }}
          >
            {lang === "zh-CN" ? "取消" : "Cancel"}
          </button>
        </div>
      ) : cadImportModalState && (
        <Suspense fallback={null}>
          <CadImportModal
            open
            exactDxf={cadImportModalState.exactDxfSource&&exactDxfFlow?{source:cadImportModalState.exactDxfSource,flow:exactDxfFlow}:undefined}
            fileName={cadImportModalState.fileName}
            parsedDoc={cadImportModalState.parsedDoc}
            conversionProblem={cadImportModalState.conversionProblem}
            readProblem={cadImportModalState.readProblem}
            dwgInfo={cadImportModalState.dwgInfo}
            pilot={cadImportModalState.pilot}
            zh={lang === "zh-CN"}
            onConfirm={handleConfirmCadImport}
            calibration={cadImportModalState.calibration}
            onConfirmCalibrated={cadImportModalState.calibration ? (options,draft)=>void handleConfirmCadImport(options,false,draft) : undefined}
            mixedCalibration={cadImportModalState.mixedCalibration}
            mixedCalibrationBusy={cadImportModalState.mixedCalibrationBusy}
            mixedCalibrationUnavailable={cadImportModalState.mixedCalibrationUnavailable}
            onConfirmMixedCalibrated={cadImportModalState.mixedCalibration ? handleConfirmMixedCadImport : undefined}
            onConfirmReadOnlyReferences={cadImportModalState.retainedSource ? options=>void handleConfirmCadImport(options,true) : undefined}
            readOnlyReferenceBusy={cadImportModalState.retainedBusy}
            readOnlyReferenceProblem={cadImportModalState.retainedProblem}
            dwgSession={cadImportModalState.dwgSession}
            onClose={closeCadImport}
          />
        </Suspense>
      )}
    </>
  );
}

type SingleFile = (file: File) => Promise<unknown>;
type PickerEvent = (event: ChangeEvent<HTMLInputElement>) => Promise<unknown>;
interface FilePickerProps {
  referenceFileInputRef: Ref<HTMLInputElement>;
  skpFileInputRef: Ref<HTMLInputElement>;
  fileInputRef: Ref<HTMLInputElement>;
  ghFileInputRef: Ref<HTMLInputElement>;
  projectFileInputRef: Ref<HTMLInputElement>;
  importReferenceImage: SingleFile;
  openSkpFile: SingleFile;
  importGrasshopperFile: SingleFile;
  onImportFile: PickerEvent;
  onOpenProjectFile: PickerEvent;
}
export function ExchangeFilePickers({
  referenceFileInputRef, skpFileInputRef, fileInputRef, ghFileInputRef, projectFileInputRef,
  importReferenceImage, openSkpFile, importGrasshopperFile, onImportFile, onOpenProjectFile,
}: FilePickerProps) {
  return (
    <>
      <input
        ref={referenceFileInputRef}
        type="file"
        accept=".jpg,.jpeg,.png"
        aria-label="Import JPG or PNG reference image"
        style={{ display: "none" }}
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (file) void importReferenceImage(file);
        }}
      />
      <input
        ref={skpFileInputRef}
        type="file"
        accept=".skp"
        aria-label="Import SketchUp .skp file"
        style={{ display: "none" }}
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (file) void openSkpFile(file);
        }}
      />
      <input
        ref={fileInputRef}
        type="file"
        accept=".dxf,.dwg,.ply,.obj,.stl,.gltf,.glb,.svg,.off,.3dm,.step,.stp,.ifc,.iges,.tomo,.tomo3d,.json,.tomo3d.json,.blueprint.json,.orbp,.gh,.ghx,.jpg,.jpeg,.png,.skp"
        aria-label="Import CAD file, TOMO3D project, or Grasshopper .gh/.ghx file"
        style={{ display: "none" }}
        onChange={(e) => {
          void onImportFile(e);
        }}
      />
      {/* Q-23B: dedicated Grasshopper picker for the ImportGH command */}
      <input
        ref={ghFileInputRef}
        type="file"
        accept=".gh,.ghx"
        aria-label="Import Grasshopper .gh or .ghx file"
        style={{ display: "none" }}
        onChange={(e) => {
          const file = e.target.files?.[0];
          e.target.value = "";
          if (file) void importGrasshopperFile(file);
        }}
      />
      {/* Q-16B: dedicated project picker for Open / Ctrl+O */}
      <input
        ref={projectFileInputRef}
        type="file"
        accept=".tomo,.tomo3d,.tomo3d.json,.blueprint.json,.orbp,.json"
        aria-label="Open TOMO3D project"
        style={{ display: "none" }}
        onChange={(e) => {
          void onOpenProjectFile(e);
        }}
      />
    </>
  );
}
