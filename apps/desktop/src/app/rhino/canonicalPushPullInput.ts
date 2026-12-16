import type { RhinoUnitSystem } from "../../types/blueprint";
import type { ParsedCommand } from "../../rhino/commands";
import { findOptString } from "../sceneHelpers";
import { readPushPullInput } from "./pushPullInput";

/** The exact kernel edits its certified face; it does not apply the legacy
 * mesh Extrude mode. Preserve the signed document-unit input. */
export function canonicalPushPullInput(command: ParsedCommand, units: RhinoUnitSystem) {
  if (command.inMacro) return { kind: "interactiveOnly" as const };
  if (/(?:^|[\s(])mode\s*=/i.test(command.rawArgs) &&
      !/^(extend|move)$/i.test(findOptString(command.options, ["Mode"]) ?? "")) {
    return { kind: "unsupportedMode" as const };
  }
  const input = readPushPullInput(command, units, false);
  if (input.kind !== "ready" || Math.abs(input.distance) < 1e-9 || Math.abs(input.distance) >= 1e21) {
    return { kind: "distanceRequired" as const };
  }
  return { kind: "preview" as const, command: `ExactResize ${input.distance.toFixed(12)} Preview` };
}
