import { chamferLines } from "../core/geometry/chamferLines";
import { addPt, dotPt, scalePt, lengthPt, subPt, toPt, toVec3, type Pt } from "../core/geometry/math";
import { parseModelLength } from "../core/measurement";
import type { CurveData, InteractiveSessionState as Session, RhinoUnitSystem, Vec3 } from "../types/blueprint";
import type { SessionStepOutcome as Outcome } from "./interactive";

type Pair = [CurveData,CurveData];
export type ChamferEdit = { original: Pair; replacements?: Pair; line: CurveData };
type Values = { a: number; b: number; trim: boolean };
const cancel = (logMessage: string): Outcome => ({ status:"cancel", session:null, logMessage });
const pending = (session: Session, logMessage = session.prompt): Outcome => ({ status:"continue", session, logMessage });

// Only a shared endpoint determines both retained rays without per-line mouse picks.
function sharedCorner(lines: Pair): [Vec3, Vec3] | null {
  if (lines.some(c => c.kind !== "Line" || c.closed || c.points.length !== 2)) return null;
  let picks: [Vec3,Vec3] | null = null;
  for (const i of [0,1]) for (const j of [0,1]) {
    if (lengthPt(subPt(toPt(lines[0].points[i]!),toPt(lines[1].points[j]!))) > 1e-9) continue;
    if (picks) return null;
    picks = [lines[0].points[1-i]!, lines[1].points[1-j]!];
  }
  return picks;
}

function parse(text: string, units: RhinoUnitSystem, current: Values): Values | null {
  const next = { ...current };
  const tokens = text.trim().replace(/\s*=\s*/g,"=").replace(/\s*,\s*/g,",").split(/\s+/);
  const seen = new Set<string>();
  for (let i = 0; i < tokens.length; i++) {
    const token = tokens[i]!;
    const flag = /^(trim|keep)=(yes|no|true|false|1|0)$/i.exec(token);
    if (flag) {
      if (seen.has("trim")) return null;
      seen.add("trim");
      next.trim = /^trim$/i.test(flag[1]!) === /^(yes|true|1)$/i.test(flag[2]!);
      continue;
    }
    const named = /^distance([ab12])=(.+)$/i.exec(token);
    if (named) {
      const key = /^(a|1)$/i.test(named[1]!) ? "a" : "b";
      if (seen.has(key)) return null;
      seen.add(key);
      next[key] = parseModelLength(named[2]!,units) ?? NaN;
      continue;
    }
    if (seen.has("a") || seen.has("b")) return null;
    seen.add("a"); seen.add("b");
    const pair = token.replace(/^distances=/i,"").split(",");
    if (pair.length > 2) return null;
    if (pair.length === 1 && tokens[i+1] && !tokens[i+1]!.includes("=")) pair.push(tokens[++i]!);
    next.a = parseModelLength(pair[0]!,units) ?? NaN;
    next.b = pair.length === 1 ? next.a : parseModelLength(pair[1]!,units) ?? NaN;
  }
  return next.a > 1e-9 && next.b > 1e-9 ? next : null;
}

function stage(lines: Pair, picks: [Vec3,Vec3], values: Values): Session {
  const { a,b,trim } = values;
  const options = { DistanceA: `${a}m`, DistanceB: `${b}m`, Trim: trim ? "Yes" : "No" };
  const names = lines.map(c => c.name || c.id);
  return {
    commandName:"Chamfer", stepIndex:0, chamferCorner:{ lines,picks,values }, options,
    prompt:`Chamfer: A (${names[0]}) ${a}m, B (${names[1]}) ${b}m. Enter distances A,B or Trim=Yes/No. Enter to apply.`,
    selectedTargetIds:lines.map(c => c.id!), pickedPoints:[], pickConstraint:{ kind:"cplane" }, canFinishWithEnter:true,
  };
}

export function previewChamfer(s: Session) {
  const { lines,picks,values } = s.chamferCorner!;
  return chamferLines(lines[0],lines[1],picks[0],picks[1],[values.a,values.b],values.trim);
}

export function beginChamfer(selected: CurveData[], raw: string, units: RhinoUnitSystem, explicit: boolean): Outcome {
  const defaults = { a:2,b:2,trim:true };
  const values = raw.trim() ? parse(raw,units,defaults) : defaults;
  if (!values) return cancel("Chamfer: use Distances=1m,2m or DistanceA and DistanceB; Trim=Yes/No.");
  if (!selected.length) {
    return pending({commandName:"Chamfer",stepIndex:0,prompt:"Chamfer: pick the first straight line on the side to keep.",
      chamferPick:{values},options:{},selectedTargetIds:[],pickedPoints:[],pickConstraint:{kind:"cplane"},canFinishWithEnter:false});
  }
  if (selected.length !== 2 || selected.some(c => !c.id) || selected[0]!.id === selected[1]!.id)
    return cancel("Chamfer: preselect two distinct lines.");
  const lines: Pair = [selected[0]!,selected[1]!];
  const picks = sharedCorner(lines);
  if (!picks) return cancel("Chamfer: clear preselection and pick the retained sides of two straight lines.");
  const s = stage(lines,picks,values);
  const result = previewChamfer(s);
  if (!result.ok) return explicit ? cancel(result.error) : pending(s,result.error);
  return explicit ? finishChamfer(s) : pending(s);
}

export function changeChamfer(s: Session, text: string, units: RhinoUnitSystem): Outcome {
  if (s.chamferPick) {
    const values=parse(text,units,s.chamferPick.values);
    return values ? pending({...s,chamferPick:{...s.chamferPick,values}}) : pending(s,"Enter positive distances or Trim=Yes/No.");
  }
  const { lines,picks,values } = s.chamferCorner!;
  const update = parse(text,units,values);
  if (!update) return pending(s,"Chamfer: enter two positive distances, e.g. 300mm,150mm or Trim=No.");
  const next = stage(lines,picks,update);
  const result = previewChamfer(next);
  return pending(next,result.ok ? next.prompt : result.error);
}

export function finishChamfer(s: Session): Outcome {
  const result = previewChamfer(s);
  if (!result.ok) return pending(s,result.error);
  const { lines,values } = s.chamferCorner!;
  return {
    status:"commit", session:null,
    chamfer: { original:lines, replacements:values.trim ? result.lines : undefined, line:result.chamfer },
    logMessage:`Chamfer: ${values.a}m, ${values.b}m, Trim=${s.options.Trim}`,
  };
}

/** Use the raycast only for identity and side; project onto authored double-precision geometry. */
export function pickChamferLine(s:Session,line:CurveData|undefined,hit:Pt):Outcome {
  const state=s.chamferPick!;
  if (!line?.id || line.bakeSource || line.kind!=="Line" || line.closed || line.points.length!==2 || line.id===state.first?.id)
    return pending(s,"Chamfer: pick a distinct editable straight line.");
  const start=toPt(line.points[0]!), dir=subPt(toPt(line.points[1]!),start);
  const t=dotPt(subPt(hit,start),dir)/dotPt(dir,dir);
  if (!Number.isFinite(t)) return pending(s,"Chamfer: invalid segment.");
  const point=addPt(start,scalePt(dir,Math.max(0,Math.min(1,t))));
  if (!state.first) return pending({...s,stepIndex:1,pickedPoints:[point],selectedTargetIds:[line.id],
    chamferPick:{...state,first:line},prompt:"Chamfer: pick the second straight line on the side to keep."});
  const session=stage([state.first,line],[toVec3(s.pickedPoints[0]!),toVec3(point)],state.values);
  const preview=previewChamfer(session);
  if (!preview.ok && !preview.error.startsWith("Distance would")) return pending(s,preview.error);
  return pending(session,preview.ok ? session.prompt : preview.error);
}
