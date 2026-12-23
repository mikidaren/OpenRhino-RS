import { useCallback, useLayoutEffect, useRef } from "react";
import {describeSelectionContextV2,type SelectionContextPortsV2} from "../exactSelectionContextV2";
import { parseWorkbenchMacroV2 } from "../parseWorkbenchMacroV2";
import { findCommandSpec, resolveCommandInput } from "../../rhino/commands";
import { copyTranslationUsage, explicitCopyTranslation } from "../../rhino/namedTranslation";
import { explicitScaleRotate, scaleRotateUsage } from "../../rhino/explicitScaleRotate";

export type CommandOwner = () => boolean;

export interface CommandLineLease { isCurrent(): boolean }

/** A replacement document invalidates the line. An ordinary edit of this document does not. */
export function beginCommandLineLease(slot: { current: { stopped: boolean } }, document: () => object): CommandLineLease {
  const generation = document();
  const intent = slot.current = { stopped: false };
  return { isCurrent: () => !intent.stopped && slot.current === intent && document() === generation };
}

/** UI adapters read the active document at submission; no scene data or geometry engine belongs here. */
export interface CommandLinePorts {
  selectionContext?:SelectionContextPortsV2;
  resetLine(): void;
  finishEmpty(): Promise<boolean>;
  consumeToolText?(raw:string):boolean;
  settings(): { aliases: Record<string, string>; zh: boolean; contourActive: boolean };
  refuseSave(): boolean;
  newDocument(segments: readonly string[]): Promise<void>;
  resetPrimitive(): void;
  beginLine(raw: string): CommandLineLease;
  batch(raw: string, manual: boolean): Promise<void>;
  cancelPreviewTools(): void;
  repeat(): void;
  issue(text: string, inMacro: boolean, owns?: CommandOwner): Promise<void>;
  log(kind: "info" | "error", message: string): void;
}

export async function dispatchCommandLine(ports: CommandLinePorts, raw: string, manual = false, owns?: CommandOwner,
  bindingCurrent?:(scope:SelectionContextPortsV2)=>boolean): Promise<void> {
  if (owns?.() === false) return;
  if(/\bSelectionContext\b/i.test(raw)&&parseWorkbenchMacroV2(raw).some(s=>/^SelectionContext(?:\s|$)/i.test(s))){
    const zh=ports.settings().zh;
    if(!manual||owns||!/^SelectionContext$/i.test(raw.trim())){
      ports.log("error",zh?"请单独手动输入 SelectionContext。":"SelectionContext must be entered directly and alone.");return;
    }
    ports.log("info",await describeSelectionContextV2(ports.selectionContext,zh,undefined,bindingCurrent));return;
  }
  // Explicit desktop persistence is not macro text or a tool operand. Decide
  // before cancelling a preview, replacing a line lease or resetting a picker.
  if (/\b(?:SaveToLibrary|OpenFromLibrary)\b/i.test(raw)) {
    const parts=parseWorkbenchMacroV2(raw);
    if(parts.some(part=>/^(?:SaveToLibrary|OpenFromLibrary)(?:\s|$)/i.test(part))) {
      if(!manual||owns||parts.length!==1||parts[0]!==raw.trim()){
        ports.log("error","Project library commands must be entered directly and alone.");return;
      }
      if(ports.settings().contourActive){ports.log("info","Finish or cancel the active exact contour first.");return;}
      return ports.issue(raw.trim(),false);
    }
  }
  ports.resetLine();
  if (!raw.trim() && await ports.finishEmpty()) return;
  if (manual&&!owns&&ports.consumeToolText?.(raw)) return;
  const segments = parseWorkbenchMacroV2(raw);
  const { aliases, zh, contourActive } = ports.settings();
  if (contourActive) {
    ports.log("info", "Finish or cancel the active exact contour first.");
    return;
  }
  const tokenOf = (segment: string) => segment.split(/\s+/, 1)[0]!;
  if (segments.length === 1) {
    const token = tokenOf(segments[0]!);
    const canonical = findCommandSpec(token, aliases)?.name ?? token.replace(/^[-_!]+/, "");
    // Refuse before replacing an owner's cold intent or cancelling its preview.
    if (/^save(?:as|project|acopy)?$/i.test(canonical) && ports.refuseSave()) return;
  }
  if (segments.some(segment => {
    const token = tokenOf(segment);
    return /^[-_!]*new$/i.test(token) || findCommandSpec(token, aliases)?.name === "New";
  })) return ports.newDocument(segments);
  if (segments.length) ports.resetPrimitive();
  const inMacro = segments.length > 1;
  if (inMacro) for (const segment of segments) {
    const parsed = resolveCommandInput(segment, aliases);
    const name = parsed?.spec.name;
    if (parsed && name === "Copy" && !explicitCopyTranslation(parsed.rawArgs)) {
      ports.log("error", copyTranslationUsage(zh));
      return;
    }
    if (parsed && (name === "Scale" || name === "Rotate") && !explicitScaleRotate(name, parsed.rawArgs)) {
      ports.log("error", scaleRotateUsage(name, zh));
      return;
    }
  }
  const intent = ports.beginLine(raw);
  // Validate the complete line before a BoxBatch or any other segment mutates the document.
  if (/(?:^|[;\r\n])\s*(?:[!_]\s*)*BoxBatch\b/i.test(raw) &&
      (!/["']/.test(raw) || segments.some(s => /^BoxBatch\b/i.test(s)))) {
    return ports.batch(raw, manual);
  }
  const single = segments.length === 1 ? tokenOf(segments[0]!).toLowerCase() : "";
  if (single !== "save" && single !== "saveas") ports.cancelPreviewTools();
  if (!segments.length) {
    if (!raw.trim()) ports.repeat();
    return;
  }
  if (inMacro) ports.log("info", `Macro: running ${segments.length} commands.`);
  for (const segment of segments) {
    if (inMacro && (!intent.isCurrent() || owns?.() === false)) return;
    await ports.issue(segment, inMacro, owns);
    if (inMacro && (!intent.isCurrent() || owns?.() === false)) return;
  }
}

/** Stable keyboard/viewport entry; abandoned React renders never publish their adapters. */
export function useCommandDispatch(ports: CommandLinePorts) {
  const latest = useRef(ports);
  useLayoutEffect(() => { latest.current = ports; }, [ports]);
  return useCallback((raw: string, manual = false, owns?: CommandOwner) =>
    dispatchCommandLine(latest.current, raw, manual, owns, scope=>latest.current.selectionContext?.viewV2===scope.viewV2), []);
}
