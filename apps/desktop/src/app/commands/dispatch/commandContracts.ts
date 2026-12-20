import type { CurveData,InteractiveSessionState } from "../../../types/blueprint";
import type { DocSnapshot } from "../../types";
import type { SessionStepOutcome } from "../../../rhino/interactive";
import type { CommandLogEntry } from "../../../types/blueprint";

export type CommandLog = (kind: CommandLogEntry["kind"], text: string, warnings?: readonly string[]) => void;
export type CommandCommit = (patch: Partial<DocSnapshot>, record?: boolean | "replace") => boolean;
export type BeginInteractiveCommand = (name: string, options: Record<string,string>, targetIds: string[],
  sourceCurve?: CurveData | null, component?: InteractiveSessionState["componentTransform"],
  facePlane?: InteractiveSessionState["facePlane"], allowSketchCircleFace?: boolean,
  rectanglePlaneDefault?: boolean, ownsExactPrimitive?: () => boolean) => InteractiveSessionState;
export type PendingPrimitiveSubmit = (pick: NonNullable<SessionStepOutcome["exactPrimitiveV2"]>) => Promise<void>;
