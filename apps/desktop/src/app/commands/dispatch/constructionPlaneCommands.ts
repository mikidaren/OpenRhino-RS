import type { CommandLog } from "./commandContracts";
import type { LegacyCommandSnapshot } from "./commandOwnership";
import { saveNamedCPlanes } from "../../appHelpers";
import { planarMeshNormal } from "../../../viewport/gumball";
import { WORLD_FRONT_CPLANE,WORLD_RIGHT_CPLANE,WORLD_TOP_CPLANE,cplaneFromNormal,cplaneFromPoints,type CPlaneState } from "../../../viewport/cplane";
import { parseModelLength, type MeasurementUnit } from "../../../core/measurement";
import { computeMeshStats } from "../../../api/bridge";
import { runExactWorldFront } from "../../rhino/exactWorldFront";
import { findOptString,fmtVec } from "../../sceneHelpers";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";
import type { DocumentStore } from "../../documentStore";
import type { RhinoOptionsState,ModelingAids,TriMeshData } from "../../../types/blueprint";
import type { ExactDocumentRegistry } from "../../rhino/exactDocument";
import type { PendingExplicitEdit } from "./commandOwnership";
import type { AidKey,Pt } from "../../types";
import type { ParsedCommand } from "../../../rhino/commands";

export interface ConstructionPlanesPorts {
  setCplane: React.Dispatch<React.SetStateAction<CPlaneState>>;
  setNamedCplanes: React.Dispatch<React.SetStateAction<Record<string, CPlaneState>>>;
  documentStore: DocumentStore<LegacyCommandSnapshot>;
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  exactRegistry: { readonly current: ExactDocumentRegistry | null; };
  aidsRef: React.MutableRefObject<ModelingAids>;
  pendingExplicitEdits: React.MutableRefObject<Set<PendingExplicitEdit>>;
  cplaneRef: React.MutableRefObject<CPlaneState>;
  cplaneStackRef: React.MutableRefObject<{ stack: CPlaneState[]; index: number; }>;
  namedCplanesRef: React.MutableRefObject<Record<string, CPlaneState>>;
  historyLinksRef: React.MutableRefObject<Map<string, string>>;
  log: CommandLog;
  pushHistory: () => void;
  allMeshesNow: () => TriMeshData[];
  resolveSelected: () => TriMeshData[];
  exactEditSubmitting: () => boolean;
  exactPreviewCancel: () => boolean;
  toggleAid: (key: AidKey) => void;
}
export interface ConstructionPlanesInput {
  parsed: ParsedCommand;
  name: string;
  options: Record<string, string>;
  vec: (aliases: string[], fallback: Pt) => Pt;
  setCPlaneLive: (next: CPlaneState, label: string) => void;
}

function pointOption(
  parsed: ParsedCommand, options: Record<string, string>, aliases: string[], fallback: Pt,
  units: MeasurementUnit,
): Pt | undefined {
  if (!parsed.hasExplicitArgs) return fallback;
  // Look only at supplied keys so a catalog default cannot mask an alias.
  const explicit = parsed.explicitOptions;
  const supplied = explicit
    ? Object.fromEntries(Object.entries(options).filter(([key]) => explicit.has(key)))
    : options;
  const raw = findOptString(supplied, aliases);
  if (raw === undefined) return fallback;
  const coordinates = raw.split(",");
  const x = parseModelLength(coordinates[0], units);
  if (x === null) return;
  if (coordinates.length === 1) return [x, fallback[1], fallback[2]];
  if (coordinates.length > 3) return;
  const y = parseModelLength(coordinates[1], units);
  const z = coordinates.length === 2 ? fallback[2] : parseModelLength(coordinates[2], units);
  if (y !== null && z !== null) return [x, y, z];
}

export function routeConstructionPlanes(ports: ConstructionPlanesPorts, input: ConstructionPlanesInput): CommandRouteResult {
  const {
    setCplane, setNamedCplanes, documentStore, rhinoOptionsRef, exactRegistry, aidsRef,
    pendingExplicitEdits, cplaneRef, cplaneStackRef, namedCplanesRef, historyLinksRef, log,
    pushHistory, allMeshesNow, resolveSelected, exactEditSubmitting, exactPreviewCancel, toggleAid,
  } = ports;
  const { parsed, name, options, setCPlaneLive } = input;
  if (name === "CPlaneWorldTop") {
    setCPlaneLive({ ...WORLD_TOP_CPLANE }, "World Top");
    return;
  }
  if (name === "CPlaneWorldFront") {
    const applyFront=()=>setCPlaneLive({ ...WORLD_FRONT_CPLANE }, "World Front");
    if (!exactRegistry.current) applyFront();
    else if (!runExactWorldFront(
      ()=>exactEditSubmitting() || [...pendingExplicitEdits.current].some(job=>
        !job.cancelled && job.session===documentStore.session),
      ()=>{exactPreviewCancel();},applyFront,
    )) {
      log("info",rhinoOptionsRef.current.appearance.language==="zh-CN"
        ? "CPlane：请等当前精确编辑结束后再切换工作平面。"
        : "CPlane: wait for the pending exact edit to finish before changing the construction plane.");
    }
    return;
  }
  if (name === "CPlaneWorldRight") {
    setCPlaneLive({ ...WORLD_RIGHT_CPLANE }, "World Right");
    return;
  }
  if (name === "CPlane3Pt") {
    const units = rhinoOptionsRef.current.units;
    const origin = pointOption(parsed, options, ["Origin", "Point", "Center", "Base"], [0, 0, 0], units);
    const xPoint = pointOption(parsed, options, ["XPoint", "PointX", "XAxis", "Point1"], [1, 0, 0], units);
    const yPoint = pointOption(parsed, options, ["YPoint", "PointY", "YAxis", "Point2"], [0, 1, 0], units);
    if (!origin || !xPoint || !yPoint) {
      log("error", "CPlane3Pt: enter three points with valid coordinates.");
      return;
    }
    const next = cplaneFromPoints(origin, xPoint, yPoint);
    if (!next) {
      log("error", "CPlane3Pt: points are collinear — pick three non-collinear points.");
      return;
    }
    setCPlaneLive(next, "3-Point");
    return;
  }
  if (name === "CPlaneOrigin") {
    const point = pointOption(parsed, options, ["Point", "Origin", "Center"], [0, 0, 0], rhinoOptionsRef.current.units);
    if (!point) {
      log("error", "CPlaneOrigin: enter a point with valid coordinates.");
      return;
    }
    setCPlaneLive({ ...cplaneRef.current, origin: point }, `origin ${fmtVec(point)}`);
    return;
  }
  if (name === "CPlaneObject") {
    const target = resolveSelected()[0] ?? allMeshesNow().slice(-1)[0];
    if (!target) {
      log("error", "CPlaneObject: no mesh in the scene.");
      return;
    }
    const normalVec = planarMeshNormal(target);
    if (!normalVec) {
      log("error", `CPlaneObject: ${target.name} is not planar.`);
      return;
    }
    const center = computeMeshStats(target).center;
    setCPlaneLive(
      cplaneFromNormal(center, [normalVec.x, normalVec.y, normalVec.z], `Object: ${target.name}`),
      `object ${target.name}`,
    );
    return;
  }
  if (name === "CPlanePrevious" || name === "CPlaneNext") {
    const hist = cplaneStackRef.current;
    const nextIndex = name === "CPlaneNext" ? hist.index + 1 : hist.index - 1;
    if (nextIndex < 0 || nextIndex >= hist.stack.length) {
      log(
        "info",
        `CPlane: no ${name === "CPlaneNext" ? "next" : "previous"} CPlane (${hist.index + 1}/${hist.stack.length}).`,
      );
      return;
    }
    hist.index = nextIndex;
    const target = hist.stack[nextIndex] as CPlaneState;
    cplaneRef.current = target;
    setCplane(target);
    log(
      "result",
      `CPlane: ${name === "CPlaneNext" ? "next" : "previous"} → ${target.name} (${hist.index + 1}/${hist.stack.length}).`,
    );
    return;
  }
  if (name === "NamedCPlane") {
    const requested = (findOptString(options, ["Name", "CPlane"]) ?? parsed.rawArgs).trim();
    const action = (findOptString(options, ["Action", "Mode"]) ?? "").toLowerCase();
    const map = namedCplanesRef.current;
    if (!requested) {
      const keys = Object.keys(map);
      log(
        "info",
        `NamedCPlane: ${keys.length} saved${keys.length ? ` (${keys.join(", ")})` : ""} — NamedCPlane Name=Office saves/restores, Action=delete removes.`,
      );
      return;
    }
    const key = Object.keys(map).find((k) => k.toLowerCase() === requested.toLowerCase());
    if (action === "delete" || action === "remove") {
      if (!key) {
        log("error", `NamedCPlane: “${requested}” not found.`);
        return;
      }
      const next = { ...map };
      delete next[key];
      namedCplanesRef.current = next;
      setNamedCplanes(next);
      saveNamedCPlanes(next);
      log("result", `NamedCPlane: deleted “${key}”.`);
      return;
    }
    if (key && action !== "save") {
      setCPlaneLive(map[key] as CPlaneState, `named “${key}” restored`);
      return;
    }
    const next = { ...map, [requested]: cplaneRef.current };
    namedCplanesRef.current = next;
    setNamedCplanes(next);
    saveNamedCPlanes(next);
    log("result", `NamedCPlane: saved current CPlane as “${requested}”.`);
    return;
  }
  if (name === "RecordHistory") {
    const next = !aidsRef.current.recordHistory;
    toggleAid("recordHistory");
    log("result", `RecordHistory: ${next ? "ON — parent edits now update children live" : "OFF"}.`);
    return;
  }
  if (name === "PurgeHistory") {
    const count = historyLinksRef.current.size;
    if (count) pushHistory();
    historyLinksRef.current.clear();
    log("result", `PurgeHistory: cleared ${count} history link(s).`);
    return;
  }
  return NEXT_COMMAND;
}
