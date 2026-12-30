// ArrayPolar has a numeric dialogue, not a distance along the cursor ray.
// Rhino 9: https://docs.mcneel.com/rhino/9/help/en-us/commands/array.htm
const maxItems = 10000; // Bound the synchronous ghost/clone loop.
export function validPolarCount(n: number) {
  return Number.isInteger(n) && n >= 2 && n <= maxItems;
}
export function validPolarAngle(n: number) {
  return Number.isFinite(n) && n !== 0 && Math.abs(n) <= 360;
}

export function polarInput(text: string, step: number) {
  if (typeof text !== "string") return;
  const named = /^(items|count|angle)\s*=\s*(.*)$/i.exec(text);
  if (!named && (!step || !/^[+.\d-]/.test(text) || text.includes(","))) return;
  const angle = named ? named[1]!.toLowerCase() === "angle" : step === 2;
  const raw = (named?.[2] ?? text).trim();
  const value = /^[+-]?(?:\d+\.?\d*|\.\d+)(?:[eE][+-]?\d+)?$/.test(raw) ? Number(raw) : NaN;
  if (angle ? !validPolarAngle(value) : !validPolarCount(value)) {
    return { error: angle ? "Enter a nonzero fill angle from -360 to 360." : `Enter a whole item count from 2 to ${maxItems}.` };
  }
  return { angle, value, commit: angle && !named };
}

// Original is item zero. Close a complete turn without duplicating it;
// partial arcs must reach the requested end in either direction.
export function polarCopyAngles(count: number, fill: number, limit = count - 1): number[] {
  if (!validPolarCount(count) || !validPolarAngle(fill)) return [];
  const intervals = Math.abs(fill) === 360 ? count : count - 1;
  const n = Math.min(count - 1, Math.max(0, Math.floor(limit)));
  // Sparse preview always includes the last copy. Commit uses the full schedule.
  return Array.from({ length: n }, (_, i) => {
    const k = n === 1 ? count - 1 : 1 + Math.round(i * (count - 2) / (n - 1));
    return fill * k / intervals;
  });
}

/** Preserve the original cardinal quarter-turn wire for its certified stations. */
export function exactPolarQuarterTurn(count:number,fill:number,axis:readonly number[]):number|undefined {
  if(!Array.isArray(axis) || count<2 || count>4 || !validPolarCount(count) || !validPolarAngle(fill) || axis.length!==3 ||
    !axis.every(Number.isFinite) || axis.filter(v=>v!==0).length!==1)return;
  const intervals=Math.abs(fill)===360?count:count-1;
  const quarter=fill/intervals/90;
  if(!Number.isInteger(quarter) || Math.abs(quarter)<1 || Math.abs(quarter)>3 ||
    (Math.abs(quarter)===2 && count>2))return;
  return quarter;
}

/** Candidate for native polar_angle; Rust remains authoritative for geometry. */
export function exactPolarAngleStep(count:number,fill:number,axis:readonly number[]):number|undefined {
  if(!Array.isArray(axis)) return undefined;
  const len=Math.hypot(...axis);
  if(count>4097||!validPolarCount(count)||!validPolarAngle(fill)||axis.length!==3||
     !axis.every(Number.isFinite)||!Number.isFinite(len)||len<=1e-12)return;
  const intervals=Math.abs(fill)===360?count:count-1;
  const step=fill/intervals*Math.PI/180, turn=2*Math.PI, margin=8*Number.EPSILON*turn;
  if(!Number.isFinite(step)||Math.abs(step)<=margin||Math.abs(step)*(count-1)>=turn-margin)return;
  return step;
}
