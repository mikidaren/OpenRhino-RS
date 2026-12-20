import {isExactJsonCommandDraft} from "../rhino/commandInputSanitize";
import {parseRhinoMacro} from "../rhino/macroRunner";

/** Semicolons and line breaks in exact analytic JSON are command data.
 * Never split a rejected literal into additional executable commands. */
export const parseWorkbenchMacroV2 = (raw:string): string[] =>
  isExactJsonCommandDraft(raw) ? [raw.trim().replace(/^[!_]+/, "")] : parseRhinoMacro(raw);
