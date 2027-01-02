import { afterEach, expect, it, vi } from "vitest";
import { captureExactLayerCreationV2 } from "../../exactLayerCreationV2";
import type { KernelReadProjectionV2 } from "../../kernelReadProjectionV2";
import { resolveCommandInput } from "../../../rhino/commands";
import { setViewportInteractionProfile, viewportInteractionGeneration, viewportInteractionProfile } from "../../../rhino/interactionPreference";
import { WORLD_TOP_CPLANE } from "../../../viewport/cplane";
import type { InteractiveSessionState } from "../../../types/blueprint";
import { runParsedCommandV2, type RunParsedCommandV2Ports } from "./runParsedCommandV2";

const id = (n: number) => "00000000-0000-4000-8000-" + String(n).padStart(12, "0");
const defaultLayer = {
  id: id(1), name: "Default", parent: null, material: null, color: [40,100,140,0] as const,
  plot_color: [0,0,0,0] as const, plot_weight_mm: 0, visible: true, locked: false, expanded: true,
};
const commands = ["Arc", "ArcCenter", "Arc _StartPoint _ThroughPoint"] as const;
const startingProfile = viewportInteractionProfile();
afterEach(() => { setViewportInteractionProfile(startingProfile); });

function fixture(existing: boolean) {
  const lease = { documentId: "doc", revision: existing ? 1 : 0 };
  const view = { ...lease, caches: [], curveCaches: [], pointCaches: [], unavailable: [],
    ...(existing ? { documentGraph: { status: "ready", layers: [defaultLayer], objects: [],
      groups: [], definitions: [], instances: [], materials: [] } } : {}),
  } as unknown as KernelReadProjectionV2;
  const execute = vi.fn(async () => ({ kind: "published" }));
  const owner = { controller: { execute } };
  const session = {}, interactiveSessionRef = { current: null as InteractiveSessionState | null };
  const shellLayer = { name: "Layer 01", color: [50,110,190] as [number,number,number] };
  let serial = 100;
  const captureLayerCreation = vi.fn((allow?: boolean) => captureExactLayerCreationV2(() => ({
    session, workspaceRevision: 0, layerName: shellLayer.name, layerVersion: 0, selectionVersion: 0,
    view, owner, lease, defaultWritable: false, shellLayer,
  }), () => id(serial++), allow));
  const executeParsedBody = vi.fn();
  const ports = {
    documentStore: { session, revision: 0, getKernelReadProjectionV2: () => view },
    rhinoOptionsRef: { current: { units: "m" } }, cplaneRef: { current: WORLD_TOP_CPLANE },
    readPane: () => "front", interactiveSessionRef, setArraySession: (s: InteractiveSessionState | null) => {
      interactiveSessionRef.current = s;
    },
    exactV2: { locked: () => existing, active: () => owner, current: () => lease },
    exactEligible: () => true, captureLayerCreation, solidTool: { cancel: vi.fn() },
    exactSurface: { cancel: vi.fn() }, exactCurveEdit: { cancel: vi.fn() },
    primitiveGate: { reset: vi.fn() }, featurePicker: { cancel: vi.fn() }, log: vi.fn(), executeParsedBody,
  } as unknown as RunParsedCommandV2Ports;
  const run = (command: string) =>
    runParsedCommandV2(ports, resolveCommandInput(command, undefined, { authority: "exactV2" })!);
  const pick = (point: [number,number,number]) => {
    const mode = interactiveSessionRef.current!;
    mode.exactCurveConstruction!.point(point, { session: mode, pane: "front", generation: viewportInteractionGeneration() });
  };
  return { lease, execute, executeParsedBody, captureLayerCreation, interactiveSessionRef, run, pick };
}

it.each(commands.flatMap(command => ([false,true] as const).map(existing => [command,existing] as const)))(
  "allows %s as the first geometry on a writable unbound named layer (existing native graph: %s)",
  async (command, existing) => {
    setViewportInteractionProfile("rhino");
    const f = fixture(existing);
    await f.run(command);
    expect(f.captureLayerCreation).toHaveBeenCalledWith(true);
    expect(f.interactiveSessionRef.current?.pickedPoints).toEqual([]);
    const center: [number,number,number] = [2,4,1], start: [number,number,number] = [5,4,1];
    const end: [number,number,number] = [2,4,4];
    const through: [number,number,number] = [2 + 3 / Math.sqrt(2),4,1 + 3 / Math.sqrt(2)];
    const byThrough = command.includes("ThroughPoint");
    const firstPoints = byThrough ? [start,end] : [center,start];
    const last = byThrough ? through : end;
    f.pick(firstPoints[0]); f.pick(firstPoints[1]);
    const draft = f.interactiveSessionRef.current!;
    expect(draft.pickedPoints).toEqual(firstPoints);
    const preview = draft.exactCurveConstruction!.preview(last);
    expect(Boolean(preview?.guideLines.length || preview?.curves.length)).toBe(true);
    draft.exactDocumentCancel?.();
    f.interactiveSessionRef.current = null;
    expect(f.execute).not.toHaveBeenCalled();

    await f.run(command);
    f.pick(firstPoints[0]); f.pick(firstPoints[1]);
    if (command === "ArcCenter") f.interactiveSessionRef.current!.exactCurveConstruction!.text("90");
    else f.pick(last);
    await Promise.resolve();
    expect(f.execute).toHaveBeenCalledOnce();
    expect(f.execute).toHaveBeenCalledWith(f.lease, expect.objectContaining({
      type: "document_edit", edit: { kind: "create_on_new_layer", edit: expect.objectContaining({
        layer: expect.objectContaining({ name: "Layer 01" }),
        geometry: expect.objectContaining({ type: "arc" }),
      }) },
    }));
    expect(f.executeParsedBody).not.toHaveBeenCalled();
    expect(f.interactiveSessionRef.current).toBeNull();
  },
);
