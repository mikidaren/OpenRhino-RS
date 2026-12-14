/*
 * Lazy loader for the six large gap-fill dispatcher packs (Q-6B).
 *
 * The packs (`gapFillR67`, `gapFillR68`, `workflowCommandsR69`,
 * `gapFillR610`, `gapFillR611`, `gapFillR92`) used to be statically
 * imported by `App.tsx`, which pushed `dist/assets/index-*.js` past
 * Vite's 700 kB chunk-size warning. Each pack is now reached only via
 * `import()` here, so Rollup emits one async chunk per pack and the
 * entry chunk stays small.
 *
 * Contract:
 *  - First invocation of a pack starts (and caches) exactly one
 *    dynamic-import Promise; concurrent callers share it.
 *  - Once a pack has resolved, `tryExecute…Sync` dispatches
 *    synchronously with no Promise overhead (the fast path used after
 *    the idle preload, or after any earlier command already loaded it).
 *  - `execute…Lazy` awaits the cached Promise when needed, then calls
 *    the real dispatcher with the caller's context object unchanged.
 *  - `preloadGapFillPacks()` warms the remaining R6 packs during browser idle time
 *    (`requestIdleCallback` where available) so interactive commands
 *    normally hit the synchronous path. It is a no-op in non-DOM hosts.
 *
 * Only `import type` is used for the context types, so this module
 * never pulls a dispatcher into the entry chunk at type-check or
 * runtime.
 */
import { isR610Command } from "./r610Names";
import { isR92Command } from "./r92Names";
import type { GapFillR67Ctx } from "../core/geometry/gapFillR67";
import type { GapFillR68Ctx } from "../core/geometry/gapFillR68";
import type { WorkflowR69Ctx } from "./workflowCommandsR69";
import type { GapFillR610Ctx } from "./gapFillR610";
import type { GapFillR611Ctx } from "./gapFillR611";
import type { GapFillR92Ctx } from "./gapFillR92";

export type { GapFillR67Ctx, GapFillR68Ctx, WorkflowR69Ctx, GapFillR610Ctx, GapFillR611Ctx, GapFillR92Ctx };

export type GapFillPackId = "r67" | "r68" | "r69" | "r610" | "r611" | "r92";

export const GAP_FILL_PACK_IDS: readonly GapFillPackId[] = [
  "r67",
  "r68",
  "r69",
  "r610",
  "r611",
  "r92",
] as const;

type GapFillDispatcher = (cmdLower: string, rawArgs: string, ctx: never) => boolean;

export interface LoadedGapFillPack {
  id: GapFillPackId;
  execute: (cmdLower: string, rawArgs: string, ctx: unknown) => boolean;
}

type ModuleR67 = typeof import("../core/geometry/gapFillR67");
type ModuleR68 = typeof import("../core/geometry/gapFillR68");
type ModuleR69 = typeof import("./workflowCommandsR69");
type ModuleR610 = typeof import("./gapFillR610");
type ModuleR611 = typeof import("./gapFillR611");
type ModuleR92 = typeof import("./gapFillR92");

let moduleR67: ModuleR67 | null = null;
let moduleR68: ModuleR68 | null = null;
let moduleR69: ModuleR69 | null = null;
let moduleR610: ModuleR610 | null = null;
let moduleR611: ModuleR611 | null = null;
let moduleR92: ModuleR92 | null = null;

let promiseR67: Promise<ModuleR67> | null = null;
let promiseR68: Promise<ModuleR68> | null = null;
let promiseR69: Promise<ModuleR69> | null = null;
let promiseR610: Promise<ModuleR610> | null = null;
let promiseR611: Promise<ModuleR611> | null = null;
let promiseR92: Promise<ModuleR92> | null = null;

let preloadScheduled = false;

/* ------------------------------------------------------------------ */
/* Per-pack loaders (one cached Promise + one loaded-module slot each) */
/* ------------------------------------------------------------------ */

export function loadGapFillR67(): Promise<ModuleR67> {
  if (moduleR67) return Promise.resolve(moduleR67);
  if (!promiseR67) {
    promiseR67 = import("../core/geometry/gapFillR67").then((m) => {
      moduleR67 = m;
      return m;
    });
  }
  return promiseR67;
}

export function loadGapFillR68(): Promise<ModuleR68> {
  if (moduleR68) return Promise.resolve(moduleR68);
  if (!promiseR68) {
    promiseR68 = import("../core/geometry/gapFillR68").then((m) => {
      moduleR68 = m;
      return m;
    });
  }
  return promiseR68;
}

export function loadWorkflowR69(): Promise<ModuleR69> {
  if (moduleR69) return Promise.resolve(moduleR69);
  if (!promiseR69) {
    promiseR69 = import("./workflowCommandsR69").then((m) => {
      moduleR69 = m;
      return m;
    });
  }
  return promiseR69;
}

export function loadGapFillR610(): Promise<ModuleR610> {
  if (moduleR610) return Promise.resolve(moduleR610);
  if (!promiseR610) {
    promiseR610 = import("./gapFillR610").then((m) => {
      moduleR610 = m;
      return m;
    });
  }
  return promiseR610;
}

export function loadGapFillR611(): Promise<ModuleR611> {
  if (moduleR611) return Promise.resolve(moduleR611);
  if (!promiseR611) {
    promiseR611 = import("./gapFillR611").then((m) => {
      moduleR611 = m;
      return m;
    });
  }
  return promiseR611;
}

export function loadGapFillR92(): Promise<ModuleR92> {
  if (moduleR92) return Promise.resolve(moduleR92);
  if (!promiseR92) {
    promiseR92 = import("./gapFillR92").then((m) => {
      moduleR92 = m;
      return m;
    });
  }
  return promiseR92;
}

export function loadGapFillPack(id: GapFillPackId): Promise<LoadedGapFillPack> {
  const wrap = <M extends { [k: string]: unknown }>(p: Promise<M>, fnName: string): Promise<LoadedGapFillPack> =>
    p.then((m) => ({
      id,
      execute: (cmdLower: string, rawArgs: string, ctx: unknown) =>
        (m[fnName] as GapFillDispatcher)(cmdLower, rawArgs, ctx as never),
    }));
  switch (id) {
    case "r67":
      return wrap(loadGapFillR67(), "executeGapFillR67Command");
    case "r68":
      return wrap(loadGapFillR68(), "executeGapFillR68Command");
    case "r69":
      return wrap(loadWorkflowR69(), "executeWorkflowCommandR69");
    case "r610":
      return wrap(loadGapFillR610(), "executeGapFillR610Command");
    case "r611":
      return wrap(loadGapFillR611(), "executeGapFillR611Command");
    case "r92":
      return wrap(loadGapFillR92(), "executeGapFillR92Command");
  }
}

/** Load every pack (share-cached with the per-pack loaders above). */
export function loadAllGapFillPacks(): Promise<LoadedGapFillPack[]> {
  return Promise.all(GAP_FILL_PACK_IDS.map((id) => loadGapFillPack(id)));
}

export function isGapFillPackLoaded(id: GapFillPackId): boolean {
  switch (id) {
    case "r67":
      return moduleR67 !== null;
    case "r68":
      return moduleR68 !== null;
    case "r69":
      return moduleR69 !== null;
    case "r610":
      return moduleR610 !== null;
    case "r611":
      return moduleR611 !== null;
    case "r92":
      return moduleR92 !== null;
  }
}

/** Forget cached modules/promises (tests only; next call re-imports). */
export function resetLazyGapFillLoader(): void {
  moduleR67 = moduleR68 = moduleR69 = moduleR610 = moduleR611 = moduleR92 = null;
  promiseR67 = promiseR68 = promiseR69 = promiseR610 = promiseR611 = promiseR92 = null;
  preloadScheduled = false;
}

/* ------------------------------------------------------------------ */
/* Synchronous fast paths (return `null` while a pack is not loaded)   */
/* ------------------------------------------------------------------ */

export function tryExecuteGapFillR67CommandSync(
  cmdLower: string,
  rawArgs: string,
  ctx: GapFillR67Ctx,
): boolean | null {
  return moduleR67 ? moduleR67.executeGapFillR67Command(cmdLower, rawArgs, ctx) : null;
}

export function tryExecuteGapFillR68CommandSync(
  cmdLower: string,
  rawArgs: string,
  ctx: GapFillR68Ctx,
): boolean | null {
  return moduleR68 ? moduleR68.executeGapFillR68Command(cmdLower, rawArgs, ctx) : null;
}

export function tryExecuteWorkflowR69CommandSync(
  cmdLower: string,
  rawArgs: string,
  ctx: WorkflowR69Ctx,
): boolean | null {
  return moduleR69 ? moduleR69.executeWorkflowCommandR69(cmdLower, rawArgs, ctx) : null;
}

export function tryExecuteGapFillR610CommandSync(
  cmdLower: string,
  rawArgs: string,
  ctx: GapFillR610Ctx,
): boolean | null {
  return moduleR610 ? moduleR610.executeGapFillR610Command(cmdLower, rawArgs, ctx) : null;
}

export function tryExecuteGapFillR611CommandSync(
  cmdLower: string,
  rawArgs: string,
  ctx: GapFillR611Ctx,
): boolean | null {
  return moduleR611 ? moduleR611.executeGapFillR611Command(cmdLower, rawArgs, ctx) : null;
}

export function tryExecuteGapFillR92CommandSync(
  cmdLower: string,
  rawArgs: string,
  ctx: GapFillR92Ctx,
): boolean | null {
  return moduleR92 ? moduleR92.executeGapFillR92Command(cmdLower, rawArgs, ctx) : null;
}

/* ------------------------------------------------------------------ */
/* Async dispatchers (sync fast-path, otherwise await the cached load) */
/* ------------------------------------------------------------------ */

export async function executeGapFillR67CommandLazy(
  cmdLower: string,
  rawArgs: string,
  ctx: GapFillR67Ctx,
): Promise<boolean> {
  const fast = tryExecuteGapFillR67CommandSync(cmdLower, rawArgs, ctx);
  if (fast !== null) return fast;
  const m = await loadGapFillR67();
  return m.executeGapFillR67Command(cmdLower, rawArgs, ctx);
}

export async function executeGapFillR68CommandLazy(
  cmdLower: string,
  rawArgs: string,
  ctx: GapFillR68Ctx,
): Promise<boolean> {
  const fast = tryExecuteGapFillR68CommandSync(cmdLower, rawArgs, ctx);
  if (fast !== null) return fast;
  const m = await loadGapFillR68();
  return m.executeGapFillR68Command(cmdLower, rawArgs, ctx);
}

export async function executeWorkflowCommandR69Lazy(
  cmdLower: string,
  rawArgs: string,
  ctx: WorkflowR69Ctx,
): Promise<boolean> {
  const fast = tryExecuteWorkflowR69CommandSync(cmdLower, rawArgs, ctx);
  if (fast !== null) return fast;
  const m = await loadWorkflowR69();
  return m.executeWorkflowCommandR69(cmdLower, rawArgs, ctx);
}

export async function executeGapFillR610CommandLazy(
  cmdLower: string,
  rawArgs: string,
  ctx: GapFillR610Ctx,
  stillCurrent?: () => boolean,
): Promise<boolean> {
  if (!isR610Command(cmdLower ?? "")) return false;
  const m = moduleR610 ?? await loadGapFillR610();
  // Another command may already have warmed the pack since capture.
  if (stillCurrent && !stillCurrent()) {
    ctx.log?.("error", "Command stopped: document, selection or command changed while loading.");
    return true;
  }
  return m.executeGapFillR610Command(cmdLower, rawArgs, ctx);
}

export async function executeGapFillR611CommandLazy(
  cmdLower: string,
  rawArgs: string,
  ctx: GapFillR611Ctx,
): Promise<boolean> {
  const fast = tryExecuteGapFillR611CommandSync(cmdLower, rawArgs, ctx);
  if (fast !== null) return fast;
  const m = await loadGapFillR611();
  return m.executeGapFillR611Command(cmdLower, rawArgs, ctx);
}

export async function executeGapFillR92CommandLazy(
  cmdLower: string,
  rawArgs: string,
  ctx: GapFillR92Ctx,
  captureValidity?: () => () => boolean,
): Promise<boolean> {
  // The App tries every pack before ordinary commands such as Polyline.
  if (!isR92Command(cmdLower ?? "")) return false;
  const fast = tryExecuteGapFillR92CommandSync(cmdLower, rawArgs, ctx);
  if (fast !== null) return fast;
  const stillCurrent = captureValidity?.();
  const m = await loadGapFillR92();
  if (stillCurrent && !stillCurrent()) {
    ctx.log?.("error", "Command stopped: document or selection changed while loading.");
    return true;
  }
  return m.executeGapFillR92Command(cmdLower, rawArgs, ctx);
}

/* ------------------------------------------------------------------ */
/* Sequential dispatch across whichever contexts the caller supplies   */
/* ------------------------------------------------------------------ */

export interface LazyGapFillContexts {
  r67?: GapFillR67Ctx;
  r68?: GapFillR68Ctx;
  r69?: WorkflowR69Ctx;
  r610?: GapFillR610Ctx;
  r611?: GapFillR611Ctx;
  r92?: GapFillR92Ctx;
}

/**
 * Try each supplied pack in the historical App.tsx order
 * (r67 → r68 → r69 → r610 → r611 → r92). Returns `true` as soon as a
 * pack claims the command; packs without a context are skipped.
 */
export async function dispatchLazyGapFillCommand(
  cmdLower: string,
  rawArgs: string,
  contexts: LazyGapFillContexts,
): Promise<boolean> {
  if (contexts.r67 && (await executeGapFillR67CommandLazy(cmdLower, rawArgs, contexts.r67))) return true;
  if (contexts.r68 && (await executeGapFillR68CommandLazy(cmdLower, rawArgs, contexts.r68))) return true;
  if (contexts.r69 && (await executeWorkflowCommandR69Lazy(cmdLower, rawArgs, contexts.r69))) return true;
  if (contexts.r610 && (await executeGapFillR610CommandLazy(cmdLower, rawArgs, contexts.r610))) return true;
  if (contexts.r611 && (await executeGapFillR611CommandLazy(cmdLower, rawArgs, contexts.r611))) return true;
  if (contexts.r92 && (await executeGapFillR92CommandLazy(cmdLower, rawArgs, contexts.r92))) return true;
  return false;
}

/* ------------------------------------------------------------------ */
/* Idle background preload                                             */
/* ------------------------------------------------------------------ */

interface IdleWindow {
  requestIdleCallback?: (
    callback: () => void,
    options?: { timeout?: number },
  ) => number;
}

/**
 * Warm packs without name filters during idle time so the first real command can use
 * the synchronous fast path. Idempotent; safe to call from a mount
 * effect. Falls back to a macrotask timer outside browsers that lack
 * `requestIdleCallback`, and does nothing when no timer exists (SSR).
 */
export function preloadGapFillPacks(): void {
  if (preloadScheduled) return;
  preloadScheduled = true;
  const run = (): void => {
    void Promise.all(GAP_FILL_PACK_IDS.filter(id => id !== "r92" && id !== "r610").map(loadGapFillPack)).catch(() => undefined);
  };
  const host = globalThis as IdleWindow & typeof globalThis;
  if (typeof host.requestIdleCallback === "function") {
    host.requestIdleCallback(run, { timeout: 3000 });
  } else if (typeof host.setTimeout === "function") {
    host.setTimeout(run, 0);
  }
}

/** Alias kept short for call sites that read better in effects. */
export const preloadLazyGapFillPacks = preloadGapFillPacks;
