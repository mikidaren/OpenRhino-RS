import { buildShaderProgramGuard, OrderedTextSpriteBatch } from "./orderedTextSpriteBatch";
import { SelectedCadCurveBatch } from "./selectedCadCurveBatch";

export type CadDisplayPilot=ReturnType<typeof createCadDisplayPilot>;

/** No references to a device name, network, project data or preference.
 * The normal entry reaches this module only through its opt-in lazy import.
 * Browser proofs may inject this factory without modifying the normal entry. */
export function createCadDisplayPilot() {
  const curves=new SelectedCadCurveBatch();
  const text=new OrderedTextSpriteBatch(buildShaderProgramGuard);
  return {
    curves,text,
    dispose(){curves.revoke();text.dispose();},
  };
}
