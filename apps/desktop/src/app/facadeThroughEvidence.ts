// Geometric check on already identified, registered void boundaries.
// It does not identify a DWG class, authenticate a source or write geometry.
type Bounds = readonly [number, number];
type Unit = "mm" | "cm" | "m" | "in" | "ft";
type Registration = { axis: "X" | "Y"; reference: string; units: Unit; unitsDeclared: true };
export type RegisteredAperture = Registration & {
  wallDepth: Bounds;
  openingRun: Bounds;
  openingZ: Bounds;
};
export type RegisteredVoidWitness = Registration & (
  | { kind: "plan-void"; depth: Bounds; openingRun: Bounds }
  | { kind: "section-void"; depth: Bounds; cutAt: number; openingZ: Bounds }
);

const scale: Record<Unit,number> = { mm:.001, cm:.01, m:1, in:.0254, ft:.3048 };
const tolerance = .00001; // 0.01 mm in registered world space.
function scaleOf(w: Registration) {
  if (w.unitsDeclared !== true || !Object.prototype.hasOwnProperty.call(scale,w.units)) return null;
  return scale[w.units];
}
function interval(raw: Bounds, units: number): Bounds | null {
  if (!Array.isArray(raw) || raw.length!==2 || !raw.every(v=>typeof v==="number")) return null;
  const [a,b]=raw.map(v=>v*units);
  if (!Number.isFinite(a) || !Number.isFinite(b) || Math.abs(a-b)<=2*tolerance) return null;
  return [Math.min(a,b),Math.max(a,b)];
}
const same=(a:Bounds,b:Bounds)=>a.every((v,i)=>Math.abs(v-b[i])<=tolerance);

/** Refuses narrower, wider, mirrored-unregistered or unrelated evidence.
 * Endpoint direction is immaterial; coordinate registration is not. */
export function proveFacadeThroughOpening(aperture:RegisteredAperture, witness:RegisteredVoidWitness) {
  if (!aperture.reference.trim() || aperture.reference!==witness.reference || aperture.axis!==witness.axis)
    return {ok:false as const,reason:"unregistered"};
  const a=scaleOf(aperture), w=scaleOf(witness);
  if (!a || !w) return {ok:false as const,reason:"units"};
  const sides=interval(aperture.wallDepth,a), depth=interval(witness.depth,w);
  const run=interval(aperture.openingRun,a), z=interval(aperture.openingZ,a);
  if (!sides || !depth || !run || !z) return {ok:false as const,reason:"geometry"};
  if (!same(sides,depth)) return {ok:false as const,reason:"depth"};
  if (witness.kind==="plan-void") {
    const witnessRun=interval(witness.openingRun,w);
    if (!witnessRun || !same(run,witnessRun)) return {ok:false as const,reason:"opening"};
  } else if (witness.kind==="section-void") {
    const cut=typeof witness.cutAt==="number" ? witness.cutAt*w : NaN, sectionZ=interval(witness.openingZ,w);
    // A cut at a jamb or for another opening is not the same aperture.
    if (!Number.isFinite(cut) || cut<=run[0]+tolerance || cut>=run[1]-tolerance ||
        !sectionZ || !same(z,sectionZ)) return {ok:false as const,reason:"opening"};
  } else return {ok:false as const,reason:"unregistered"};
  return {ok:true as const,via:witness.kind};
}
