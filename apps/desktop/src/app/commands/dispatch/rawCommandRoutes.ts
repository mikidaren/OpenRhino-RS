import { NEXT_COMMAND, type CommandRouteResult } from "./routeResult";

export interface RawCommandRoutes {
  repeat(): void;
  guard(text: string, token: string, inMacro: boolean): CommandRouteResult;
  project(text: string, token: string): CommandRouteResult;
  extension(text: string, token: string): CommandRouteResult;
  catalog(text: string, inMacro: boolean, owns?: () => boolean): Promise<void>;
}

/** A route miss never yields: exact/Save/plugin overrides take precedence over catalog lookup. */
export async function dispatchRawCommand(routes: RawCommandRoutes, raw: string, inMacro = false, owns?: () => boolean) {
  if (owns?.() === false) return;
  const text = raw.trim();
  if (!text) return routes.repeat();
  const token = text.split(/\s+/, 1)[0]!;
  const guarded = routes.guard(text, token, inMacro);
  if (guarded !== NEXT_COMMAND) return guarded;
  const project = routes.project(text, token);
  if (project !== NEXT_COMMAND) return project;
  const extension = routes.extension(text, token);
  if (extension !== NEXT_COMMAND) return extension;
  return routes.catalog(text, inMacro, owns);
}

