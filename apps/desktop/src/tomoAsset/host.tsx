import { lazy, Suspense, type ComponentProps, type RefObject } from "react";
import {
  RHINO_RIGHT_PANELS,
  TOMO_RIGHT_EXTENSIONS,
  type RhinoRightPanelPorts,
} from "../components/rhinoRightPanelRegistry";
import type { DockTab } from "../app/types";
import { downloadProject } from "../app/projectPersistence";
import { loadRenderPane } from "../render/preparePane";
import { AssetDialog, AssetShelf } from "./AssetPanel";
import { Workspace, type Context } from "./workspace";
export { Workspace, AssetShelf };
export { AssetTools } from "./AssetPanel";

export function assetFiles(w: Workspace, name: () => string) {
  return {
    getName: (asName?: string) => asName?.trim() || name(),
    packaged: () => {
      const { textures, finishes, responses, emission } = w.usedResources();
      return w.instances.length + textures.length + finishes.length + responses.length + emission.length > 0;
    },
    download: (text: string, filename: string) =>
      downloadProject(w.resources(text) ?? text, filename),
  };
}
type Capture = Parameters<typeof import("./capture").captureSelection>;
export function AssetPanels({
  ctx,
  zh,
  strip,
  selection,
}: {
  ctx: Context;
  zh: boolean;
  strip: boolean;
  selection: () => [Capture[2], Capture[3], Capture[4]];
}) {
  return (
    <>
      <AssetDialog
        zh={zh}
        w={ctx.w}
        selection={() => {
          const [, picks, view] = selection();
          return [picks, view];
        }}
        capture={async (name) => {
          const selected = selection();
          const { captureSelection } = await import("./capture");
          return captureSelection(name, ctx.unit, ...selected);
        }}
      />
      {strip && <AssetShelf zh={zh} w={ctx.w} strip />}
    </>
  );
}
const Pane = lazy(loadRenderPane);
export function StudioPane({
  host,
  ...props
}: Omit<ComponentProps<typeof Pane>, "sceneVisibility"> & { host: RefObject<HTMLElement> }) {
  return (
    <section
      onPointerDownCapture={() => {
        props.scenes.lastRender.current = true;
      }}
      ref={host}
      style={{ position: "relative", flex: "1 1 0", minWidth: 0, minHeight: 0 }}
    >
      <Suspense fallback={<output role="status">{props.zh ? "正在加载 TOMO 渲染…" : "Loading TOMO Render…"}</output>}>
        <Pane {...props} sceneVisibility={props.scenes.visibility} />
      </Suspense>
    </section>
  );
}
const panelIds = {
  tomoai: "TomoAI",
  assets: "TomoAsset",
  properties: "Properties",
  layers: "Layers",
  shortcuts: "Help",
  layerStates: "LayerStateManager",
  materials: "Materials",
} as const;
export function dockPanels(
  tab: DockTab,
  rhino: boolean,
  zh: boolean,
  sun: boolean,
  open: boolean,
  openPanel: (tab: DockTab) => () => void,
  ports: RhinoRightPanelPorts,
) {
  const visibleDockTab =
    !rhino && (tab === "assets" || tab === "materials" || tab === "layerStates" || tab === "tomoai")
      ? "properties"
      : tab;
  const panel = panelIds[visibleDockTab];
  const activeDockPanel = sun ? ("Sun" as const) : open ? panel : undefined;
  const rightPanels: RhinoRightPanelPorts = { ...ports };
  for (const key of Object.keys(panelIds) as DockTab[]) rightPanels[panelIds[key]] = openPanel(key);
  const dockTitle = [...RHINO_RIGHT_PANELS, ...TOMO_RIGHT_EXTENSIONS].find(([id]) => id === panel)?.[zh ? 1 : 2];
  return { visibleDockTab, activeDockPanel, rightPanels, dockTitle };
}
