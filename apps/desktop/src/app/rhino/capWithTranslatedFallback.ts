import type { TriMeshData } from "../../types/blueprint";
import { stageAxisCap } from "./capAxis";
import { stageTranslatedCap } from "./capTranslatedShell";

export function stageCapWithTranslatedFallback(mesh:TriMeshData) {
  try {
    return {...stageAxisCap(mesh),family:"axis" as const};
  } catch (legacyError) {
    try {
      const staged=stageTranslatedCap(mesh);
      if(!staged.tiltedEnds)throw legacyError;
      return {...staged,family:"translated" as const};
    } catch {
      // Existing unrecognised, partial and otherwise invalid meshes continue
      // to fail unchanged, with the same legacy reason as before.
      throw legacyError;
    }
  }
}
