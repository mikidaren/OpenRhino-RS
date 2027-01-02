import {exactSceneCommandRefusalV2,needsExactSceneGuardV2} from "../../exactSceneCommandGuardV2";
import type {KernelReadProjectionV2} from "../../kernelReadProjectionV2";
import {isM2EditV2} from "../../m2NamesV2";
import {isSubdPrimitiveV2} from "../../exactSubdToolV2";
import {isOrderedExactEdit} from "../../orderedExactEditV2";
import {exactPointDefinitionV2} from "../../exactPointCatalogV2";
import type { CommandLog } from "./commandContracts";
import { isModelCommandV2 } from "../../workbenchFeaturePickerV2";
import { isWorkbenchExportV2 } from "../../workbenchExportOptionsV2";
import {isExactEdgeFeatureV2} from "../../exactSolidFeatureV2";
import {isExactSolidBatchFeatureV2} from "../../exactSolidBatchFeatureV2";
import {isExactFaceCommandV2} from "../../exactFaceCommandToolV2";
import { isExactToolbarArgumentCommandV2,type createExactAppSessionV2 } from "../../exactAppSessionV2";
import { resolveSketchCommandInput,SUPER_LINE } from "../../../rhino/sketchSuperLine";
import { viewportInteractionProfile } from "../../../rhino/interactionPreference";
import { formatCommandOptions,suggestCommands,type ParsedCommand } from "../../../rhino/commands";
import { isInteractiveViewportCommand } from "../../../rhino/interactive";
import { t } from "../../../i18n";
import type { RhinoOptionsState,InteractiveSessionState } from "../../../types/blueprint";
import type { ActivePromptState } from "../../../components/CommandBar";
import type { Pt } from "../../types";

export interface ResolveRawCatalogCommandPorts {
  rhinoOptionsRef: Readonly<{ readonly current: RhinoOptionsState; }>;
  setActivePrompt: React.Dispatch<React.SetStateAction<(ActivePromptState & { surfaceDrawing?: { session: InteractiveSessionState; rim: Pt[]; height(point: Pt): number; current(): boolean; pick(point: Pt): void; } | undefined; }) | null>>;
  setLastCommand: React.Dispatch<React.SetStateAction<string | null>>;
  lastExecutedRef: React.MutableRefObject<ParsedCommand | null>;
  log: CommandLog;
  exactV2: ReturnType<typeof createExactAppSessionV2>;
  exactEligible: () => boolean;
  currentExactProjection?:()=>KernelReadProjectionV2|undefined;
  hasSelectedAnnotation?:()=>boolean;
  canRouteBlueprintMove?:(parsed:ParsedCommand)=>boolean;
}

export async function resolveRawCatalogCommand(ports: ResolveRawCatalogCommandPorts, text: string, inMacro: boolean, issue: (parsed: ParsedCommand, current?: () => boolean) => Promise<void>, ownsAiSession?: () => boolean) {
  const {
    rhinoOptionsRef, setActivePrompt, setLastCommand, lastExecutedRef, log, exactV2, exactEligible,
  } = ports;
  const sketchup = viewportInteractionProfile() === "sketchup";
  const blankSubd=exactEligible()&&/^[_!]*(?:SubDPlane|SubDBox|SubDSphere|SubDCylinder)\b/i.test(text);
  const catalog=(exactV2.locked()||blankSubd||!sketchup&&exactEligible()&&/^[_!]*(?:NurbsCurve|Circle|Arc|Polyline|Rectangle|Plane3Point|PlaneVertical|ExtrudeCrvSolid)\b/i.test(text))?{authority:"exactV2"} as const:undefined, parsed=resolveSketchCommandInput(catalog?text.replace(/^([_!]*)Scale3D(?=\s|$)/i,"$1ScaleNU"):text,sketchup,inMacro,rhinoOptionsRef.current.customAliases,catalog);
  const guard=parsed??resolveSketchCommandInput(text,sketchup,inMacro,rhinoOptionsRef.current.customAliases)??
    (!sketchup&&(exactV2.active?.()||exactEligible())?resolveSketchCommandInput(text,false,inMacro,rhinoOptionsRef.current.customAliases,{authority:"exactV2"}):undefined);
  // A current native Blueprint preview is edited by its own graph/selected
  // Bake transaction, not by an empty model-document Move. Claim only the
  // interactive preview route before applying the ordinary scene guard.
  if(guard?.spec.name==="Move"&&!sketchup&&!inMacro&&!ownsAiSession&&!guard.rawArgs.trim()&&ports.canRouteBlueprintMove?.(guard)){
    log("command",text);lastExecutedRef.current={...guard,options:{...guard.options}};setLastCommand(guard.spec.name);
    await issue(guard);return;
  }
  if(guard&&needsExactSceneGuardV2(guard.spec.name)&&!(guard.spec.name==="Delete"&&ports.hasSelectedAnnotation?.())){const refusal=exactSceneCommandRefusalV2(guard.spec.name,guard.rawArgs,{rhino:!sketchup,activeOwner:!!exactV2.active?.(),eligibleBlank:exactEligible(),view:ports.currentExactProjection?.()});
    if(refusal){log("info",refusal);return;}}
  if (!parsed) {
    // On an empty Rhino document the ribbon can introduce these tools,
    // but there is no model to pick or export. Do not create an owner,
    // treat the command as unknown, or replace an ordinary legacy command.
    if (!sketchup && !exactV2.locked() && exactEligible()) {
      const exactName=resolveSketchCommandInput(text,false,inMacro,rhinoOptionsRef.current.customAliases,{authority:"exactV2"})?.spec.name;
      if (exactName && (isModelCommandV2(exactName) || isWorkbenchExportV2(exactName))) {
        log("info",exactName+": "+t(rhinoOptionsRef.current.appearance.language,"feature.openModelFirst"));
        return;
      }
    }
    const firstToken = text.split(/\s+/)[0] ?? text;
    const suggestions = suggestCommands(firstToken,3,rhinoOptionsRef.current.customAliases,catalog).map(s=>s.name);
    log(
      "error",
      `Unknown command “${firstToken}”.${suggestions.length ? ` Did you mean: ${suggestions.join(", ")}?` : " Type Help for the command list."}`,
    );
    return;
  }
  log("command", sketchup && !inMacro && !parsed.hasExplicitArgs && parsed.spec.name==="Line" ? SUPER_LINE : text);
  if (
    !inMacro && !((exactV2.locked()||viewportInteractionProfile()==="rhino"||isSubdPrimitiveV2(parsed.spec.name)&&exactEligible())&&isM2EditV2(parsed.spec.name,parsed.rawArgs)) && !(exactV2.locked()&&(isOrderedExactEdit(parsed.spec.name)||isExactEdgeFeatureV2(parsed.spec.name)||isExactSolidBatchFeatureV2(parsed.spec.name)||isExactFaceCommandV2(parsed.spec.name)||isExactToolbarArgumentCommandV2(parsed.spec.name)||parsed.spec.name==="Loft"||parsed.spec.name==="PlanarSrf")) &&
    parsed.spec.interactive &&
    !((!sketchup||exactV2.locked())&&exactPointDefinitionV2(parsed.spec.name)) &&
    parsed.spec.name !== "PushPull" &&
    !parsed.hasExplicitArgs &&
    !isInteractiveViewportCommand(parsed.spec.name) &&
    (parsed.spec.options?.length ?? 0) > 0
  ) {
    setActivePrompt({ spec: parsed.spec, values: { ...parsed.options } });
    log("info", `${parsed.spec.prompt} ${formatCommandOptions(parsed.spec, parsed.options)}`);
    return;
  }
  /* Q-19B: inside a macro (`_Box; _SelAll`) no segment may stall on the
     interactive prompt — run it with explicit (default) args instead. */
  const isMirror = parsed.spec.name === "Mirror";
  const copyOnly = /^(Scale1D|Scale2D|Scale|Rotate|Rotate3D|Mirror)$/.test(parsed.spec.name) && /^copy\s*=\s*(yes|no)$/i.test(parsed.rawArgs);
  if (inMacro && isMirror && copyOnly) {
    log("error", "Mirror: specify the plane in a macro; no geometry changed.");
    return;
  }
  const toExecute = inMacro ? { ...parsed, hasExplicitArgs: true, inMacro:true }
    : copyOnly ? { ...parsed, hasExplicitArgs: false } : parsed;
  lastExecutedRef.current = { ...toExecute, options: { ...toExecute.options } };
  setLastCommand(parsed.spec.name);
  await issue(toExecute, ownsAiSession);

}
