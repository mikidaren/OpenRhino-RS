import type { ParsedCommand,RhinoCommandSpec } from "../../../rhino/commands";
import type { LayoutSheet } from "../../../viewport/drafting";
import type { Pt } from "../../types";
import type { createSubdCommandOperations } from "./createSubdCommandOperations";
import type { CPlaneState } from "../../../viewport/cplane";
import { prepareWaveLAndR8Route } from "../../waveLAndR8Route";

export interface GapBudgetR6PackInput {
  current(): boolean;
  parsed: ParsedCommand;
  name: string;
  commandLayout: { current: () => boolean; write: (next: LayoutSheet | ((sheet: LayoutSheet) => LayoutSheet)) => void; show: (open: boolean) => void; };
  selectCommandMeshes: (ids: string[]) => void;
  selectCommandCurves: (ids: string[]) => void;
  validR610: (() => boolean) | undefined;
  options: Record<string, string>;
}

export function createGapBudgetR6Pack(bind: (input: GapBudgetR6PackInput) => Parameters<typeof import("../gapFillR6Commands").executeGapFillR6Command>[0]) {
  return async (input: GapBudgetR6PackInput): Promise<boolean> => {
    const {
      parsed, name, commandLayout, selectCommandMeshes, selectCommandCurves, validR610, options,
    } = input;
    /* ---- Wave R6-7B..R6-10B (extracted to ./app/commands/gapFillR6Commands) ---- */
    {
      const { executeGapFillR6Command } = await import("../gapFillR6Commands");
      if (!input.current()) return true;
      if (
        await executeGapFillR6Command(
          bind(input),
          name,
          parsed.rawArgs,
          options,
          parsed.hasExplicitArgs,
        )
      ) {
        return true;
      }
    }
    return false;
  };
}

export interface GapR9PackInput {
  current(): boolean;
  parsed: ParsedCommand;
  name: string;
  commandLayout: { current: () => boolean; write: (next: LayoutSheet | ((sheet: LayoutSheet) => LayoutSheet)) => void; show: (open: boolean) => void; };
  selectCommandMeshes: (ids: string[]) => void;
  selectCommandCurves: (ids: string[]) => void;
  capturePackValidity: () => () => boolean;
  options: Record<string, string>;
  num: (aliases: string[], fallback: number) => number;
  centerVec: (fallback?: Pt) => Pt;
  createSubDBoxCage: typeof import("../../../core/geometry/subd").createSubDBoxCage;
  createSubDConeCage: typeof import("../../../core/geometry/subd").createSubDConeCage;
  createSubDCylinderCage: typeof import("../../../core/geometry/subd").createSubDCylinderCage;
  createSubDPlaneCage: typeof import("../../../core/geometry/subd").createSubDPlaneCage;
  createSubDSphereCage: typeof import("../../../core/geometry/subd").createSubDSphereCage;
  createSubDTorusCage: typeof import("../../../core/geometry/subd").createSubDTorusCage;
  commitSubDEntries: ReturnType<typeof createSubdCommandOperations>["commitSubDEntries"];
  createSubDObject: ReturnType<typeof createSubdCommandOperations>["createSubDObject"];
}

export function createGapR9Pack(bind: (input: GapR9PackInput) => Parameters<typeof import("../gapFillR611AndR9Commands").executeGapFillR611AndR9Command>[0]) {
  return async (input: GapR9PackInput): Promise<boolean> => {
    const {
      parsed, name, commandLayout, selectCommandMeshes, selectCommandCurves, capturePackValidity,
      options, num, centerVec, createSubDBoxCage, createSubDConeCage, createSubDCylinderCage,
      createSubDPlaneCage, createSubDSphereCage, createSubDTorusCage, commitSubDEntries,
      createSubDObject,
    } = input;
    /* ---- Wave R6-11B & R9-2B (extracted to ./app/commands/gapFillR611AndR9Commands) ---- */
    {
      const { executeGapFillR611AndR9Command } = await import("../gapFillR611AndR9Commands");
      if (!input.current()) return true;
      if (
        await executeGapFillR611AndR9Command(
          bind(input),
          name,
          parsed.rawArgs,
          options,
          parsed.hasExplicitArgs,
        )
      ) {
        return true;
      }
    }
    return false;
  };
}

export interface SubdR7PackInput {
  current(): boolean;
  parsed: ParsedCommand;
  spec: RhinoCommandSpec;
  name: string;
  options: Record<string, string>;
  applyToSubD: ReturnType<typeof createSubdCommandOperations>["applyToSubD"];
  commitSubDEntries: ReturnType<typeof createSubdCommandOperations>["commitSubDEntries"];
  createSubDObject: ReturnType<typeof createSubdCommandOperations>["createSubDObject"];
  resolveSubDEntries: ReturnType<typeof createSubdCommandOperations>["resolveSubDEntries"];
  selectedSubDEntries: ReturnType<typeof createSubdCommandOperations>["selectedSubDEntries"];
}

export function createSubdR7Pack(bind: (input: SubdR7PackInput) => Parameters<typeof import("../subdR7Commands").executeSubdR7Command>[0]) {
  return async (input: SubdR7PackInput): Promise<boolean> => {
    const {
      parsed, spec, name, options, applyToSubD, commitSubDEntries, createSubDObject,
      resolveSubDEntries, selectedSubDEntries,
    } = input;
    /* ---- Rhino 7 SubD suite (R7-1B, extracted to ./app/commands/subdR7Commands) ---- */
    const { executeSubdR7Command } = await import("../subdR7Commands");
    if (!input.current()) return true;
    if (
      await executeSubdR7Command(
        bind(input),
        name,
        parsed.rawArgs,
        options,
        parsed.hasExplicitArgs,
      )
    ) {
      return true;
    }
    return false;
  };
}

export interface WaveR8PackInput {
  current(): boolean;
  ownsAiSession: (() => boolean) | undefined;
  parsed: ParsedCommand;
  name: string;
  pendingEditCurrent: () => boolean;
  options: Record<string, string>;
  num: (aliases: string[], fallback: number) => number;
  vec: (aliases: string[], fallback: Pt) => Pt;
  setCPlaneLive: (next: CPlaneState, label: string) => void;
}

export function createWaveR8Pack(bind: (input: WaveR8PackInput, engine: typeof import("../../../viewport/rhino8") | undefined) => Parameters<typeof import("../waveLAndR8Commands").executeWaveLAndR8Command>[0], loadRhino8Module: () => Promise<typeof import("../../../viewport/rhino8")>) {
  return async (input: WaveR8PackInput): Promise<boolean> => {
    const {
      ownsAiSession, parsed, name, pendingEditCurrent, options, num, vec, setCPlaneLive,
    } = input;
    /* ---- Wave L & Rhino 8 suite (extracted to ./app/commands/waveLAndR8Commands) ---- */
    {
      const current = () => pendingEditCurrent() && ownsAiSession?.() !== false;
      const route = prepareWaveLAndR8Route(name, current,
        () => import("../waveLAndR8Commands"), loadRhino8Module);
      const loaded = route && await route;
      if (!input.current() || (route && (!loaded || !current()))) return true;
      if (
        loaded && await loaded.commands.executeWaveLAndR8Command(
          bind(input, loaded.engine),
          name,
          parsed.rawArgs,
          options,
        )
      ) {
        return true;
      }
    }
    return false;
  };
}

export interface LightsPackInput {
  current(): boolean;
  parsed: ParsedCommand;
  name: string;
  options: Record<string, string>;
  num: (aliases: string[], fallback: number) => number;
  vec: (aliases: string[], fallback: Pt) => Pt;
  slideSubDR7: typeof import("../../../core/geometry/subd").Slide;
  softTransformR7: typeof import("../../../core/geometry/subd").SoftTransform;
  fillMeshHoles: typeof import("../../../viewport/lazyViewportOps").fillMeshHoles;
  applyToSubD: ReturnType<typeof createSubdCommandOperations>["applyToSubD"];
  resolveSubDEntries: ReturnType<typeof createSubdCommandOperations>["resolveSubDEntries"];
}

export function createLightsPack(bind: (input: LightsPackInput) => Parameters<typeof import("../lightsAndV9Commands").executeLightsAndV9Command>[0]) {
  return async (input: LightsPackInput): Promise<boolean> => {
    const {
      parsed, name, options, num, vec, slideSubDR7, softTransformR7, fillMeshHoles, applyToSubD,
      resolveSubDEntries,
    } = input;
    /* ---- Wave R6-6B1 lights & V9 commands (extracted to ./app/commands/lightsAndV9Commands) ---- */
    {
      const { executeLightsAndV9Command } = await import("../lightsAndV9Commands");
      if (!input.current()) return true;
      if (
        await executeLightsAndV9Command(
          bind(input),
          name,
          parsed.rawArgs,
          options,
        )
      ) {
        return true;
      }
    }
    return false;
  };
}

export interface DraftingPackInput {
  current(): boolean;
  parsed: ParsedCommand;
  name: string;
  commandLayout: { current: () => boolean; write: (next: LayoutSheet | ((sheet: LayoutSheet) => LayoutSheet)) => void; show: (open: boolean) => void; };
  options: Record<string, string>;
  num: (aliases: string[], fallback: number) => number;
  vec: (aliases: string[], fallback: Pt) => Pt;
  centerVec: (fallback?: Pt) => Pt;
  computeContourCurves: typeof import("../../../viewport/lazyViewportOps").computeContourCurves;
  computeMake2D: typeof import("../../../viewport/lazyViewportOps").computeMake2D;
  computeSectionCurves: typeof import("../../../viewport/lazyViewportOps").computeSectionCurves;
  computeSilhouetteCurves: typeof import("../../../viewport/lazyViewportOps").computeSilhouetteCurves;
}

export function createDraftingPack(bind: (input: DraftingPackInput) => Parameters<typeof import("../draftingCommands").executeDraftingCommand>[0]) {
  return async (input: DraftingPackInput): Promise<boolean> => {
    const {
      parsed, name, commandLayout, options, num, vec, centerVec, computeContourCurves, computeMake2D,
      computeSectionCurves, computeSilhouetteCurves,
    } = input;
    /* ---- Drafting (extracted to ./app/commands/draftingCommands) ---- */
    {
      const { executeDraftingCommand } = await import("../draftingCommands");
      if (!input.current()) return true;
      if (
        executeDraftingCommand(
          bind(input),
          name,
          options,
        )
      ) {
        return true;
      }
    }
    return false;
  };
}
