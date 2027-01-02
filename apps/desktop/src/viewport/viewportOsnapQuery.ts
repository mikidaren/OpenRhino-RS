import type { CameraPreset, InteractiveSessionState, SnapHit } from "../types/blueprint";
import { stagedCopySnapQuery } from "./stagedCopySnaps";
import { findOsnapHit, type SnapCandidate, type SnapSegment } from "./osnap";

type OsnapInputs = Omit<Parameters<typeof findOsnapHit>[3],
  "snapCandidates" | "snapSegments" | "certifyNear" | "prevPoint"> & {
  candidates: SnapCandidate[];
  segments: SnapSegment[];
  pickedPoints?: readonly [number, number, number][];
  commandName?: string;
  copySession?: InteractiveSessionState | null;
  copyOccurrence?: Parameters<typeof stagedCopySnapQuery>[1];
};

/** Face-local snap pools never borrow model-wide segments or their Near certificates. */
export function queryViewportOsnap(x: number, y: number, preset: CameraPreset,
  { candidates, segments, pickedPoints, commandName, copySession, copyOccurrence, ...inputs }: OsnapInputs, facePoints?: SnapCandidate[],
  certifyNear?: Parameters<typeof findOsnapHit>[3]["certifyNear"]): SnapHit | null {
  const staged = facePoints ? undefined : stagedCopySnapQuery(copySession ?? undefined, copyOccurrence);
  return findOsnapHit(x, y, preset, {
    ...inputs,
    snapCandidates: facePoints ?? candidates,
    transientCandidates: commandName === "Polyline" ? pickedPoints?.map(point => ({ point, kind: "End" as const })) : staged?.points,
    transientSegments: staged?.segments,
    transientPointVisitor: staged?.visitPoints,
    transientSegmentVisitor: staged?.visitSegments,
    snapSegments: facePoints ? [] : segments,
    certifyNear: facePoints ? undefined : certifyNear,
    prevPoint: pickedPoints?.[pickedPoints.length - 1] ?? null,
  });
}
