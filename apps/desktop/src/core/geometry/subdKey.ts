import type { SoftCrease } from "./subdSoftCrease";

export interface SubDCage {
  vertices: [number, number, number][];
  faces: number[][];
  smooth: boolean;
  level: number;
  name: string;
  color: [number, number, number];
  layer: string;
  /** Rhino 7 creased edges (vertex-index pairs); honoured by `subdivideOnce`. */
  creases?: [number, number][];
  /** Finite endpoint sharpness on smooth interior control edges. */
  softCreases?: SoftCrease[];
}

export function subdivisionEdgeKey(a: number, b: number): string {
  return a < b ? `${a}_${b}` : `${b}_${a}`;
}
