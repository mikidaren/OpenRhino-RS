import { filletPickedLines } from "../core/geometry/filletPickedLines";
import { projectCornerPick } from "./cornerPick";
import { toVec3, type Pt } from "../core/geometry/math";
import { filletLineCorner } from "../core/geometry/filletLineCorner";
import { parseModelLength } from "../core/measurement";
import type { CurveData, InteractiveSessionState as Session, RhinoUnitSystem } from "../types/blueprint";
import type { SessionStepOutcome as Outcome } from "./interactive";

type Pair = [CurveData, CurveData];
export type FilletEdit = { fromPicks?: boolean; original: Pair; replacements?: Pair; arc: CurveData };
const cancel = (logMessage: string): Outcome => ({ status: "cancel", session: null, logMessage });
const pending = (session: Session, logMessage = session.prompt): Outcome => ({ status: "continue", session, logMessage });

function stage(lines: Pair, radius: number, trim: boolean): Session {
  return {
    commandName: "Fillet", stepIndex: 0, filletLines: lines,
    prompt: `Fillet: radius <${radius} m>, Trim=${trim ? "Yes" : "No"}. Enter to apply, Esc to cancel.`,
    options: { Radius: `${radius} m`, Trim: trim ? "Yes" : "No" },
    selectedTargetIds: lines.map(c => c.id!), pickedPoints: [], pickConstraint: { kind: "cplane" }, canFinishWithEnter: true,
  };
}

function parseTrim(text: string) {
  return /^(yes|true|1|on)$/i.test(text) ? true : /^(no|false|0|off)$/i.test(text) ? false : null;
}

export function beginFillet(selected: CurveData[], options: Record<string,string>, units: RhinoUnitSystem, explicit: boolean): Outcome {
  if (selected.length && (selected.length !== 2 || selected.some(c => !c.id))) return cancel("Fillet: preselect two lines sharing an endpoint or clear selection to pick sides.");
  if (Object.keys(options).some(k => k !== "Radius" && k !== "Trim")) return cancel("Fillet supports Radius and Trim only; Join is not available.");
  const radius = parseModelLength(options.Radius ?? "2m", units);
  const trim = parseTrim(options.Trim ?? "Yes");
  if (radius === null || trim === null) return cancel("Fillet: enter a length and Trim=Yes or No.");
  if (radius <= 1e-9) return cancel("Fillet: enter a positive radius.");
  if (!selected.length) return pending({
    commandName:"Fillet", stepIndex:0, filletPick:{},
    prompt:"Fillet: pick the first straight line on the side to keep.",
    options:{Radius:radius+" m", Trim:trim ? "Yes" : "No"},
    selectedTargetIds:[], pickedPoints:[], pickConstraint:{kind:"cplane"}, canFinishWithEnter:false,
  });
  const lines: Pair = [selected[0]!, selected[1]!];
  const session = stage(lines, radius, trim);
  const result = previewFillet(session);
  if (!result.ok && (explicit || result.error !== "Radius does not fit the corner.")) return cancel(result.error === "Pick two lines meeting at a corner." ? "Fillet: clear selection and pick each side to keep." : result.error);
  return explicit ? finishFillet(session) : pending(session, result.ok ? session.prompt : result.error);
}

export function previewFillet(s: Session) {
  const pair = s.filletLines!;
  if (s.pickedPoints.length === 2)
    return filletPickedLines(pair[0],pair[1],toVec3(s.pickedPoints[0]!),toVec3(s.pickedPoints[1]!),
      parseModelLength(s.options.Radius ?? "") ?? 0,s.options.Trim === "Yes");
  return filletLineCorner(pair[0], pair[1], parseModelLength(s.options.Radius ?? "") ?? 0, s.options.Trim === "Yes");
}

export function changeFillet(s: Session, text: string, units: RhinoUnitSystem): Outcome {
  const toggle = /^trim\s*=\s*(.*)$/i.exec(text);
  const trim = parseTrim(toggle?.[1] ?? s.options.Trim ?? "");
  const radius = toggle ? parseModelLength(s.options.Radius ?? "") : parseModelLength(text.replace(/^radius\s*=\s*/i,""), units);
  if (trim === null || radius === null) return pending(s,"Fillet: enter a radius or Trim=Yes/No.");
  if (radius <= 1e-9) return pending(s,"Fillet: enter a positive radius.");
  if (s.filletPick) return pending({...s,options:{Radius:radius+" m",Trim:trim ? "Yes" : "No"}});
  const next = {...stage(s.filletLines!, radius, trim), pickedPoints:s.pickedPoints};
  const result = previewFillet(next);
  return pending(next, result.ok ? next.prompt : result.error);
}

export function finishFillet(s: Session): Outcome {
  const result = previewFillet(s);
  if (!result.ok) return pending(s,result.error);
  return {
    status: "commit", session: null,
    fillet: { fromPicks:s.pickedPoints.length===2, original: s.filletLines!, replacements: s.options.Trim === "Yes" ? result.lines : undefined, arc: result.arc },
    logMessage: `Fillet: R=${s.options.Radius}, Trim=${s.options.Trim}`,
  };
}

export { applyCornerEdit as applyFilletEdit } from "./cornerEdit";

export function pickFilletLine(s:Session, candidate:CurveData|undefined, hit:Pt):Outcome {
  const first = s.filletPick!.first;
  const pick = projectCornerPick(candidate,hit,first);
  if (!pick) return pending(s,"Fillet: pick a distinct editable straight line.");
  const {line,id,point} = pick;
  if (!first) return pending({...s,stepIndex:1,pickedPoints:[point],selectedTargetIds:[id],
    filletPick:{first:line},prompt:"Fillet: pick the second straight line on the side to keep."});
  const session = stage([first,line],parseModelLength(s.options.Radius!)!,s.options.Trim==="Yes");
  session.pickedPoints = [s.pickedPoints[0]!,point];
  const result = previewFillet(session);
  if (!result.ok && result.error !== "Radius does not fit the corner.") return pending(s,result.error);
  return pending(session,result.ok ? session.prompt : result.error);
}
