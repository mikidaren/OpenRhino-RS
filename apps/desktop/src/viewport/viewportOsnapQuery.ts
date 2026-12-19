import type { CameraPreset, SnapHit } from "../types/blueprint";
import { findOsnapHit, type SnapCandidate, type SnapSegment } from "./osnap";

type OsnapInputs = Omit<Parameters<typeof findOsnapHit>[3],
  "snapCandidates" | "snapSegments" | "certifyNear" | "prevPoint"> & {
  candidates: SnapCandidate[];
  segments: SnapSegment[];
  pickedPoints?: readonly [number, number, number][];
};

/** Face-local snap pools never borrow model-wide segments or their Near certificates. */
export function queryViewportOsnap(x: number, y: number, preset: CameraPreset,
  { candidates, segments, pickedPoints, ...inputs }: OsnapInputs, facePoints?: SnapCandidate[],
  certifyNear?: Parameters<typeof findOsnapHit>[3]["certifyNear"]): SnapHit | null {
  return findOsnapHit(x, y, preset, {
    ...inputs,
    snapCandidates: facePoints ?? candidates,
    snapSegments: facePoints ? [] : segments,
    certifyNear: facePoints ? undefined : certifyNear,
    prevPoint: pickedPoints?.[pickedPoints.length - 1] ?? null,
  });
}
