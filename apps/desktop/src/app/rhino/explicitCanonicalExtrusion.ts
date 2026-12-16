import type { ParsedCommand } from "../../rhino/commands";
import { explicitExtrusionOptions } from "../../rhino/extrusionDistance";
import type { RhinoUnitSystem } from "../../types/blueprint";
import type { CanonicalExtrusionInput } from "./canonicalExtrusion";

type Context = Readonly<{
  enabled: boolean;
  profile: "rhino" | "sketchup";
  units: RhinoUnitSystem;
  selectedCurveIds: readonly string[];
  selectedMeshIds: readonly string[];
  selectedHasClosedProfile: boolean;
  selectedClosedProfileIds?: readonly string[];
}>;

/** Intent only: no geometry, authority, kernel request, preview or write.
 * The single shared host revalidates real source identity and eligibility. */
export function explicitCanonicalExtrusion(command: ParsedCommand, context: Context) {
  if (!context.enabled || context.profile !== "rhino" || command.spec.name !== "ExtrudeCrv")
    return {kind:"legacy" as const};
  const words = command.rawArgs.trim().replace(/\s*=\s*/g, "=").split(/\s+/);
  const explicitSolid = words.some(word => /^Solid=yes$/i.test(word));
  // With no explicit Solid, the existing typed Height command caps closed
  // profiles. Open profiles and explicit Solid=No still use the sheet path.
  const defaultSolid = !command.inMacro && context.selectedHasClosedProfile &&
    words.some(word => /^Height=/i.test(word)) && !words.some(word => /^Solid(?:=|$)/i.test(word));
  if (!explicitSolid && !defaultSolid) return {kind:"legacy" as const};
  if (command.inMacro) return {kind:"reject" as const, reason:"interactiveOnly" as const};
  if (words.some(word => /^(?:Direction|Both|CPlane)(?:=|$)/i.test(word)))
    return {kind:"reject" as const, reason:"unsupportedOptions" as const};
  if (words.filter(word => /^Height=/i.test(word)).length !== 1)
    return {kind:"reject" as const, reason:"explicitHeightRequired" as const};
  const typed = explicitExtrusionOptions(command.rawArgs, context.units);
  if ("error" in typed)
    return {kind:"reject" as const, reason:typed.error === "height" ? "invalidHeight" as const : "invalidSolid" as const};
  const [profileId,secondProfileId] = context.selectedCurveIds;
  if (explicitSolid && context.selectedCurveIds.length === 2) {
    const closed=context.selectedClosedProfileIds ?? [];
    if (context.selectedMeshIds.length || !profileId || !secondProfileId || profileId===secondProfileId ||
        closed.length!==2 || !closed.includes(profileId) || !closed.includes(secondProfileId))
      return {kind:"reject" as const, reason:"selectTwoClosedProfiles" as const};
    const input: CanonicalExtrusionInput = {profileId,secondProfileId,height:typed.height};
    return {kind:"prepare" as const, input};
  }
  if (context.selectedMeshIds.length || context.selectedCurveIds.length !== 1 || !profileId)
    return {kind:"reject" as const, reason:"selectOneProfile" as const};
  const input: CanonicalExtrusionInput = {profileId, height:typed.height};
  return {kind:"prepare" as const, input};
}
