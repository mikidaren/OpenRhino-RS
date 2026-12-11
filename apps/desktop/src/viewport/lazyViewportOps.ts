/* Q-25: lazy barrel for the drafting / mesh-analysis engines.
   This module is ONLY dynamically imported (by App.tsx) and never
   statically imported anywhere, so Rollup places drafting.ts and
   analysisModes.ts in a shared non-entry chunk. Importing either
   module directly from App.tsx (statically for a default value and
   dynamically for the engines) triggered Vite static+dynamic import
   warnings and pulled them into the entry chunk. */
export {
  computeContourCurves,
  computeMake2D,
  computeSectionCurves,
  computeSilhouetteCurves,
  defaultLayoutSheet,
} from "./drafting";
export {
  fillMeshHoles,
  reduceMesh,
  repairMesh,
  unweldMesh,
  weldMesh,
} from "./analysisModes";
