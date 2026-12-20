import { BOOLEAN_OPS } from "../../constants";
import { NEXT_COMMAND,type CommandRouteResult } from "./routeResult";

export interface WorkspaceOverrides {
  current(): boolean;
  documentAndView(): CommandRouteResult;
  layer(): Promise<boolean>;
  plugin(): Promise<boolean>;
  refusesMeshBoolean(): boolean;
  firstCompatibilityPack(): Promise<boolean>;
}

/** Preserve interception order, including asynchronous plugin resolution, before any compatibility edit. */
export async function beforeModelingCommands(routes: WorkspaceOverrides): Promise<boolean> {
  if (!routes.current()) return true;
  const result = routes.documentAndView();
  if (result !== NEXT_COMMAND) {
    await result;
    return true;
  }
  if (await routes.layer() || !routes.current()) return true;
  if (await routes.plugin() || !routes.current()) return true;
  if (routes.refusesMeshBoolean()) return true;
  return routes.firstCompatibilityPack();
}

/** An exact Boolean that reached the mesh compatibility layer must never fall back to triangles. */
export function refuseLegacyMeshBoolean(name: string, language: string, log: (kind: "info", text: string) => void) {
  if (!BOOLEAN_OPS[name] && name !== "BooleanSplit") return false;
  log("info", language === "zh-CN"
    ? `${name}：请选择两个 Rust 精确实体。普通网格未修改。`
    : `${name} requires two exact Rust solids. Meshes were not changed.`);
  return true;
}
