import { filletLineCorner } from "../core/geometry/filletLineCorner";
import { parseModelLength } from "../core/measurement";
import type { CurveData, InteractiveSessionState as Session, RhinoUnitSystem } from "../types/blueprint";
import type { SessionStepOutcome as Outcome } from "./interactive";

type Pair = [CurveData, CurveData];
export type FilletEdit = { original: Pair; replacements?: Pair; arc: CurveData };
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
  if (selected.length !== 2 || selected.some(c => !c.id)) return cancel("Fillet: preselect two lines sharing one endpoint.");
  if (Object.keys(options).some(k => k !== "Radius" && k !== "Trim")) return cancel("Fillet supports Radius and Trim only; Join is not available.");
  const radius = parseModelLength(options.Radius ?? "2m", units);
  const trim = parseTrim(options.Trim ?? "Yes");
  if (radius === null || trim === null) return cancel("Fillet: enter a length and Trim=Yes or No.");
  const lines: Pair = [selected[0]!, selected[1]!];
  const session = stage(lines, radius, trim);
  const result = previewFillet(session);
  if (!result.ok && (explicit || result.error !== "Radius does not fit the corner.")) return cancel(result.error);
  return explicit ? finishFillet(session) : pending(session, result.ok ? session.prompt : result.error);
}

export function previewFillet(s: Session) {
  const pair = s.filletLines!;
  return filletLineCorner(pair[0], pair[1], parseModelLength(s.options.Radius ?? "") ?? 0, s.options.Trim === "Yes");
}

export function changeFillet(s: Session, text: string, units: RhinoUnitSystem): Outcome {
  const toggle = /^trim\s*=\s*(.*)$/i.exec(text);
  const trim = parseTrim(toggle?.[1] ?? s.options.Trim ?? "");
  const radius = toggle ? parseModelLength(s.options.Radius ?? "") : parseModelLength(text.replace(/^radius\s*=\s*/i,""), units);
  if (trim === null || radius === null) return pending(s,"Fillet: enter a radius or Trim=Yes/No.");
  const next = stage(s.filletLines!, radius, trim);
  const result = previewFillet(next);
  return pending(next, result.ok ? next.prompt : result.error);
}

export function finishFillet(s: Session): Outcome {
  const result = previewFillet(s);
  if (!result.ok) return pending(s,result.error);
  return {
    status: "commit", session: null,
    fillet: { original: s.filletLines!, replacements: s.options.Trim === "Yes" ? result.lines : undefined, arc: result.arc },
    logMessage: `Fillet: R=${s.options.Radius}, Trim=${s.options.Trim}`,
  };
}

// Keep IDs, layers and unrelated scene objects. Refuse stale previews, not a partial edit.
export function applyFilletEdit(scene: CurveData[], edit: FilletEdit, arc: CurveData) {
  if (!edit.original.every(c => scene.includes(c) && scene.filter(item => item.id === c.id).length === 1)) return null;
  return [...scene.map(c => {
    const i = edit.original.indexOf(c);
    return i < 0 || !edit.replacements ? c : { ...c, points: edit.replacements[i]!.points };
  }), arc];
}
