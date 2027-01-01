/** Existing App keyboard ownership dispatches these only to the active Blueprint pane. */
export const BLUEPRINT_COPY_EVENT = "tomo3d:blueprint-copy";
export const BLUEPRINT_PASTE_EVENT = "tomo3d:blueprint-paste";
export type BlueprintClipboardEvent = Event & { message?: string };
