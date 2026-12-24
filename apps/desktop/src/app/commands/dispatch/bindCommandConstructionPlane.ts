import type { CommandLog } from "./commandContracts";
import { normalizeCPlane,type CPlaneState } from "../../../viewport/cplane";
import { fmtVec } from "../../sceneHelpers";

interface BindCommandConstructionPlanePorts {
  setCplane: React.Dispatch<React.SetStateAction<CPlaneState>>;
  cplaneRef: React.MutableRefObject<CPlaneState>;
  cplaneStackRef: React.MutableRefObject<{ stack: CPlaneState[]; index: number; }>;
  log: CommandLog;
  pushHistory: () => void;
  pristineRhino(): boolean;
}

export function bindCommandConstructionPlane(ports: BindCommandConstructionPlanePorts) {
  const {
    setCplane, cplaneRef, cplaneStackRef, log, pushHistory,
  } = ports;
  /* ---- Construction plane (CPlane) ---- */
  const setCPlaneLive = (next: CPlaneState, label: string) => {
    // A view change has its own stack. A legacy checkpoint here would make
    // this pristine document ineligible for its first native modeling command.
    if (!ports.pristineRhino()) pushHistory();
    const normalized = normalizeCPlane(next);
    cplaneRef.current = normalized;
    setCplane(normalized);
    const hist = cplaneStackRef.current;
    hist.stack = [...hist.stack.slice(0, hist.index + 1), normalized].slice(-40);
    hist.index = hist.stack.length - 1;
    log(
      "result",
      `CPlane: ${label} — origin ${fmtVec(normalized.origin)}, X ${fmtVec(normalized.xAxis)}, Y ${fmtVec(normalized.yAxis)}.`,
    );
  };
  return { setCPlaneLive };
}
