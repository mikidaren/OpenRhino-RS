import type { CurveData, TriMeshData } from "../../types/blueprint";

export interface LoftRequest {
  curves: CurveData[];
  smooth_sections: boolean;
  auto_align: boolean;
  u_steps: number;
  v_steps: number;
  chord_error: number;
  rings: number;
  seams: number;
}

export interface LoftResponse {
  mesh: TriMeshData;
  rings: CurveData[];
  seams: CurveData[];
}

export type LoftKernel = (input: LoftRequest) => LoftResponse;
