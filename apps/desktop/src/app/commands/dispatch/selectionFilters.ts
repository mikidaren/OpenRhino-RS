import type { CommandLog,CommandCommit } from "./commandContracts";
import type { LegacyCommandSnapshot } from "./commandOwnership";
import { meshIsClosed,meshSignature } from "../../appHelpers";
import { sameCadSelection } from "../../captureCadSelection";
import { releaseLayerIsolation,type LayerIsolationState } from "../../../cad/layerIsolation";
import { computeMeshStats } from "../../../api/bridge";
import { mixedSelName } from "../../rhino/mixedSelName";
import type { CurveData,Vec3,SubObjectSelection,RhinoOptionsState,InteractiveSessionState,TriMeshData } from "../../../types/blueprint";
import { findOptString,fmt2 } from "../../sceneHelpers";
import { selectedOption } from "../../dxfScope";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";
import type { PhysicalEdgePick } from "../../../viewport/marqueeSelect";
import type { GroupEditContext } from "../../../rhino/groupEdit";
import type { DocumentStore } from "../../documentStore";
import type { ExactDocumentRegistry } from "../../rhino/exactDocument";
import type { LayerState } from "../../types";
import type { ParsedCommand } from "../../../rhino/commands";

export interface SelectionFiltersPorts {
  setPhysicalEdgeSelection: React.Dispatch<React.SetStateAction<readonly PhysicalEdgePick[]>>;
  physicalEdgeRef: React.MutableRefObject<readonly PhysicalEdgePick[]>;
  nativeSubDSelectionRef: React.MutableRefObject<SubObjectSelection[]>;
  cadFileInputRef: React.MutableRefObject<HTMLInputElement | null>;
  skpFileInputRef: React.MutableRefObject<HTMLInputElement | null>;
  groupEditCtxRef: React.MutableRefObject<GroupEditContext>;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  sceneCurvesRef: { readonly current: CurveData[]; };
  hiddenMeshIdsRef: { readonly current: string[]; };
  hiddenCurveIdsRef: { readonly current: string[]; };
  exactRegistry: { readonly current: ExactDocumentRegistry | null; };
  deletedMeshIdsRef: { readonly current: string[]; };
  setSelectedMeshIds: React.Dispatch<React.SetStateAction<string[]>>;
  setSelectedCurveIds: React.Dispatch<React.SetStateAction<string[]>>;
  lockedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedMeshIdsRef: React.MutableRefObject<string[]>;
  selectedCurveIdsRef: React.MutableRefObject<string[]>;
  lockedCurveIdsRef: React.MutableRefObject<string[]>;
  layersRef: React.MutableRefObject<LayerState[]>;
  activeLayerRef: React.MutableRefObject<string>;
  interactiveSessionRef: React.MutableRefObject<InteractiveSessionState | null>;
  subObjectRef: React.MutableRefObject<SubObjectSelection | null>;
  previousSelectionRef: React.MutableRefObject<{ meshes: string[]; curves: string[]; }>;
  layerIsolationRef: React.MutableRefObject<LayerIsolationState | null>;
  log: CommandLog;
  commit: CommandCommit;
  allMeshesNow: () => TriMeshData[];
  exactEditSubmitting: () => boolean;
  exactPreviewCancel: () => boolean;
  selectComponents: (items: SubObjectSelection[], face?: SubObjectSelection | null) => void;
  handleExportCad: (selectedOnly?: boolean, currentLayerOnly?: boolean) => Promise<void>;
  handleExportSkp: (opts?: { format?: "vff" | "2017" | undefined; selectedOnly?: boolean | undefined; tessellateExact?: boolean | undefined; } | undefined) => Promise<void>;
  applyLayerIsolation: (targets: ReadonlySet<string>) => void;
}
export interface SelectionFiltersInput {
  parsed: ParsedCommand;
  name: string;
  options: Record<string, string>;
  num: (aliases: string[], fallback: number) => number;
  visibleMeshes: () => TriMeshData[];
  visibleCurves: () => CurveData[];
  rememberSelection: () => void;
  applySelection: (meshIds: string[], curveIds: string[], label: string) => void;
  curveLength: (c: CurveData) => number;
}

export function routeSelectionFilters(ports: SelectionFiltersPorts, input: SelectionFiltersInput): CommandRouteResult {
  const {
    setPhysicalEdgeSelection, physicalEdgeRef, nativeSubDSelectionRef, cadFileInputRef,
    skpFileInputRef, groupEditCtxRef, documentStore, rhinoOptionsRef, sceneCurvesRef, hiddenMeshIdsRef,
    hiddenCurveIdsRef, exactRegistry, deletedMeshIdsRef, setSelectedMeshIds, setSelectedCurveIds,
    lockedMeshIdsRef, selectedMeshIdsRef, selectedCurveIdsRef, lockedCurveIdsRef, layersRef,
    activeLayerRef, interactiveSessionRef, subObjectRef, previousSelectionRef, layerIsolationRef, log,
    commit, allMeshesNow, exactEditSubmitting, exactPreviewCancel, selectComponents, handleExportCad,
    handleExportSkp, applyLayerIsolation,
  } = ports;
  const { parsed, name, options, num, visibleMeshes, visibleCurves, rememberSelection, applySelection, curveLength } = input;
  if (name === "SelPrev") {
    const prev = previousSelectionRef.current;
    const current = { meshes: [...selectedMeshIdsRef.current], curves: [...selectedCurveIdsRef.current] };
    if (prev.meshes.length + prev.curves.length === 0) {
      log("info", "SelPrev: no previous selection recorded.");
      return;
    }
    previousSelectionRef.current = current;
    commit({ selectedMeshIds: prev.meshes, selectedCurveIds: prev.curves });
    log("result", `SelPrev: restored ${prev.meshes.length + prev.curves.length} previously selected object(s).`);
    return;
  }
  if (name === "SelPt") {
    const isPoint = (c: CurveData): boolean => {
      if (c.points.length !== 2) return false;
      const a = c.points[0] as Vec3;
      const b = c.points[1] as Vec3;
      return Math.abs(a.x - b.x) < 1e-9 && Math.abs(a.y - b.y) < 1e-9 && Math.abs(a.z - b.z) < 1e-9;
    };
    applySelection([], visibleCurves().filter(isPoint).map((c) => c.id as string), "SelPt");
    return;
  }
  if (
    name === "SelOpenCrv" ||
    name === "SelClosedCrv" ||
    name === "SelLine" ||
    name === "SelPolyline"
  ) {
    const curves = visibleCurves().filter((c) =>
      name === "SelOpenCrv"
        ? !c.closed
        : name === "SelClosedCrv"
          ? c.closed
          : name === "SelLine"
            ? c.kind === "Line"
            : c.kind === "Polyline",
    );
    applySelection([], curves.map((c) => c.id as string), name);
    return;
  }
  if (name === "SelMesh" || name === "SelOpenPolysrf" || name === "SelClosedPolysrf") {
    const meshes = visibleMeshes().filter((m) =>
      name === "SelMesh" ? true : name === "SelClosedPolysrf" ? meshIsClosed(m) : !meshIsClosed(m),
    );
    applySelection(meshes.map((m) => m.id), [], name);
    return;
  }
  if (name === "SelLayer") {
    const layer = (findOptString(options, ["Layer", "Name"]) ?? activeLayerRef.current).trim().toLowerCase();
    const meshes = visibleMeshes().filter((m) => (m.layer || "").toLowerCase() === layer);
    const curves = visibleCurves().filter((c) => (c.layer || "").toLowerCase() === layer);
    if (meshes.length + curves.length === 0) {
      log("info", `SelLayer: no visible objects on layer “${layer}”.`);
      return;
    }
    applySelection(meshes.map((m) => m.id), curves.map((c) => c.id as string), `SelLayer ${layer}`);
    return;
  }
  const exchange = routeSelectionExchange(name, options, {
    openCad: () => cadFileInputRef.current?.click(), openSkp: () => skpFileInputRef.current?.click(),
    handleExportSkp, handleExportCad, log,
  });
  if (exchange !== NEXT_COMMAND) return exchange;
  if (name === "LayIso") {
    const targets=new Set<string>();
    for (const mesh of allMeshesNow()) if (selectedMeshIdsRef.current.includes(mesh.id)) targets.add(mesh.layer || "Default");
    for (const curve of sceneCurvesRef.current) if (curve.id && selectedCurveIdsRef.current.includes(curve.id)) targets.add(curve.layer || "Default");
    if (!targets.size) targets.add(activeLayerRef.current);
    applyLayerIsolation(targets);
    return;
  }
  if (name === "LayUniso") {
    const owned=layerIsolationRef.current;
    const zh=rhinoOptionsRef.current.appearance.language === "zh-CN";
    if (!owned || owned.session!==documentStore.session) {
      log("info", zh ? "当前工程没有可恢复的图层隔离；原有隐藏状态未改变。" :
        "No layer isolation to restore in this project. Existing visibility was not changed.");
      return;
    }
    const next=releaseLayerIsolation({meshIds:hiddenMeshIdsRef.current,curveIds:hiddenCurveIdsRef.current},owned);
    commit({hiddenMeshIds:next.meshIds,hiddenCurveIds:next.curveIds,layerIsolation:null});
    log("result", zh ? "已退出图层隔离；其他隐藏状态保留。" : "Layer isolation restored. Other hides were preserved.");
    return;
  }
  if (name === "SelColor") {
    const hex = findOptString(options, ["Color"]);
    let target: [number, number, number] = [
      num(["r", "Red"], 170),
      num(["g", "Green"], 175),
      num(["b", "Blue"], 182),
    ];
    if (hex) {
      const clean = hex.replace("#", "");
      if (/^[0-9a-f]{6}$/i.test(clean)) {
        target = [
          Number.parseInt(clean.slice(0, 2), 16),
          Number.parseInt(clean.slice(2, 4), 16),
          Number.parseInt(clean.slice(4, 6), 16),
        ];
      }
    }
    const to255 = (c: [number, number, number]): [number, number, number] => {
      const max = Math.max(c[0], c[1], c[2]);
      return max <= 1.001 ? [c[0] * 255, c[1] * 255, c[2] * 255] : c;
    };
    const near = (c: [number, number, number] | undefined): boolean => {
      if (!c) return false;
      const v = to255(c);
      return (
        Math.abs(v[0] - target[0]) <= 2 &&
        Math.abs(v[1] - target[1]) <= 2 &&
        Math.abs(v[2] - target[2]) <= 2
      );
    };
    const meshes = visibleMeshes().filter((m) => near(m.color));
    const curves = visibleCurves().filter((c) => near(c.color));
    if (meshes.length + curves.length === 0) {
      log("info", `SelColor: no object matches rgb(${target.join(", ")}).`);
      return;
    }
    applySelection(meshes.map((m) => m.id), curves.map((c) => c.id as string), `SelColor rgb(${target.join(",")})`);
    return;
  }
  if (name === "SelName") {
    const owned=exactRegistry.current;
    if (owned?.scope==="mixed") {
      if (exactEditSubmitting() || interactiveSessionRef.current || groupEditCtxRef.current) return;
      const raw=(findOptString(options, ["Name", "Pattern"]) ?? parsed.rawArgs).trim();
      const scene=documentStore.getSnapshot();
      const result=mixedSelName({
        registry:owned,meshes:scene.sceneMeshes,curves:scene.sceneCurves,layers:layersRef.current,
        blockedMeshes:new Set([...hiddenMeshIdsRef.current,...lockedMeshIdsRef.current,...deletedMeshIdsRef.current]),
        blockedCurves:new Set([...hiddenCurveIdsRef.current,...lockedCurveIdsRef.current]),
      },raw);
      if (result.kind!=="picked") {
        log("info",result.kind==="ambiguous"?"SelName: several objects share this name. Use a unique object ID.":
          "SelName: enter the unique full name or ID of a visible, unlocked scene object.");
        return;
      }
      if (!sameCadSelection(selectedMeshIdsRef.current,selectedCurveIdsRef.current,result.meshIds,result.curveIds) ||
          subObjectRef.current || physicalEdgeRef.current.length || nativeSubDSelectionRef.current.length) {
        rememberSelection();
        exactPreviewCancel();
        selectComponents([]); physicalEdgeRef.current=[]; setPhysicalEdgeSelection([]);
        selectedMeshIdsRef.current=result.meshIds; setSelectedMeshIds(result.meshIds);
        selectedCurveIdsRef.current=result.curveIds; setSelectedCurveIds(result.curveIds);
      }
      log("result",`SelName “${raw}”: 1 object(s) selected.`);
      return;
    }
    const pattern = (findOptString(options, ["Name", "Pattern"]) ?? parsed.rawArgs).trim().toLowerCase();
    if (!pattern) {
      const names = [
        ...allMeshesNow().map((m) => m.name),
        ...sceneCurvesRef.current.map((c) => c.name ?? ""),
      ].filter(Boolean);
      log(
        "info",
        `SelName: ${names.length} named object(s) — pass Name=pattern. Some names: ${[...new Set(names)].slice(0, 12).join(", ")}`,
      );
      return;
    }
    const meshes = allMeshesNow().filter((m) => m.name.toLowerCase().includes(pattern));
    const curves = sceneCurvesRef.current.filter((c) => (c.name ?? "").toLowerCase().includes(pattern));
    applySelection(
      meshes.map((m) => m.id),
      curves.map((c) => c.id).filter((id): id is string => !!id),
      `SelName “${pattern}”`,
    );
    return;
  }
  if (name === "SelDup") {
    const bySig = new Map<string, string[]>();
    for (const m of visibleMeshes()) {
      const sig = meshSignature(m);
      bySig.set(sig, [...(bySig.get(sig) ?? []), m.id]);
    }
    const dupIds = [...bySig.values()].filter((ids) => ids.length > 1).flat();
    if (dupIds.length === 0) {
      log("info", "SelDup: no duplicate objects found.");
      return;
    }
    applySelection(dupIds, [], "SelDup");
    return;
  }
  if (name === "SelShortCrv") {
    const maxLen = num(["Length", "MaxLength"], 5);
    const curves = visibleCurves().filter((c) => curveLength(c) < maxLen);
    applySelection([], curves.map((c) => c.id as string), `SelShortCrv < ${fmt2(maxLen)}`);
    return;
  }
  if (name === "SelSmall") {
    const maxSize = num(["Size", "MaxSize"], 5);
    const meshes = visibleMeshes().filter((m) => {
      const s = computeMeshStats(m);
      return (
        Math.hypot(
          (s.max[0] as number) - (s.min[0] as number),
          (s.max[1] as number) - (s.min[1] as number),
          (s.max[2] as number) - (s.min[2] as number),
        ) < maxSize
      );
    });
    applySelection(meshes.map((m) => m.id), [], `SelSmall < ${fmt2(maxSize)}`);
    return;
  }
  if (name === "SelVisible") {
    applySelection(
      visibleMeshes().map((m) => m.id),
      visibleCurves().map((c) => c.id as string),
      "SelVisible",
    );
    return;
  }
  return NEXT_COMMAND;
}

export function routeSelectionExchange(name: string, options: Record<string, string>, ports:
  Pick<SelectionFiltersPorts, "handleExportSkp" | "handleExportCad" | "log"> &
  {openCad(): void; openSkp(): void}): CommandRouteResult {
  const {handleExportSkp,handleExportCad,log}=ports;
  if (name === "ImportCAD") {
    ports.openCad();
    return;
  }
  if (name === "ImportSKP") {
    ports.openSkp();
    return;
  }
  if (name === "ExportSKP") return (async () => {
    const fmt = String(findOptString(options, ["Format"]) ?? "vff").toLowerCase() === "2017" ? "2017" : "vff";
    const isYesOpt = (v: string | undefined) => /^(yes|true|1|on)$/i.test((v ?? "").trim());
    await handleExportSkp({
      format: fmt,
      selectedOnly: isYesOpt(findOptString(options, ["SelectedOnly"])),
      tessellateExact: isYesOpt(findOptString(options, ["TessellateExact"])),
    });
    return;
  })();
  if (name === "ExportCAD") return (async () => {
    const mode = selectedOption(findOptString(options, ["SelectedOnly"]), "all");
    if (!mode) { log("error","ExportCAD: use SelectedOnly=Yes or No."); return; }
    await handleExportCad(mode === "selected");
    return;
  })();
  return NEXT_COMMAND;
}
