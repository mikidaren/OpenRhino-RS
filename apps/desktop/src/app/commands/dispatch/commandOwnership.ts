import type { DocSnapshot } from "../../types";

export type LegacyCommandSnapshot = Omit<DocSnapshot, "exactRegistry" | "sceneMeshes" | "sceneCurves"> & { lastCreatedIds: string[] };
export type PendingExplicitEdit = { session: object; name: string; cancelled: boolean };
