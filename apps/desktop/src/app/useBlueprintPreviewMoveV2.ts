import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { createEvaluationBackend } from "../api/bridge";
import { readExactBodyMoveReceipt } from "../core/blueprint/blueprintPreviewMove";
import { BlueprintPreviewMoveSession } from "../core/blueprint/blueprintPreviewMoveSession";
import { createBlueprintPreviewDrawSlot } from "../core/blueprint/blueprintPreviewDraw";
import { prepareExactBlueprintBakeV2 } from "../core/blueprint/exactBlueprintBakeV2";
import { exactBlueprintStaticAliasPair } from "../core/blueprint/exactBlueprintOutputPins";
import type { EvaluationBackend, EvaluationRuntime } from "../core/blueprint/evaluationRuntime";
import type { MeasurementUnit } from "../core/measurement";
import type { ParsedCommand } from "../rhino/commands";
import type { BlueprintGraph, EvaluationResult, InteractivePreview, InteractiveSessionState, InteractiveViewportPointFrame, NodeSpec } from "../types/blueprint";
import type { createExactAppSessionV2 } from "./exactAppSessionV2";
import type { ExactAuthoringLeaseV2 } from "./exactAuthoringV2";
import type { KernelReadProjectionV2 } from "./kernelReadProjectionV2";
import type { LayerState } from "./types";
import { resolveExactBlueprintLayerV2 } from "./exactLayerCreationV2";
import { blueprintPreviewNodes } from "./blueprintLivePreview";
import { createBlueprintPreviewMoveGesture } from "./commands/dispatch/blueprintPreviewMoveGesture";

export type BlueprintMoveModeV2 = "linked" | "independent";
export type BlueprintMoveHistoryV2 = {
  commit(before: BlueprintGraph, after: BlueprintGraph): boolean;
  travel(direction: "undo" | "redo"): boolean;
};
/** Keep ordinary complete-preview picking; admit only uniquely published
 * ready single-body rows from a partial exact result. */
export function blueprintMovePreviewNodesV2(visible: EvaluationResult | null, current: EvaluationResult | null) {
  const nodes = blueprintPreviewNodes(visible, current);
  const exact = visible?.exactBlueprint;
  if (!visible || visible !== current || !exact || exact.complete) return nodes;
  const meshCounts = new Map<string, number>(), visualCounts = new Map<string, number>();
  for (const {id} of visible.meshes) meshCounts.set(id, (meshCounts.get(id) ?? 0) + 1);
  for (const {entityId} of exact.visuals ?? []) visualCounts.set(entityId, (visualCounts.get(entityId) ?? 0) + 1);
  const pins = new Map<string, boolean>();
  const address = (node: string, port: string) => JSON.stringify([node, port]);
  for (const pin of exact.pins) {
    const key = address(pin.node, pin.port);
    pins.set(key, !pins.has(key) && pin.status === "ready" && pin.memberCount === undefined);
  }
  for (const {entityId, node, port} of exact.visuals ?? []) {
    if (meshCounts.get(entityId) === 1 && visualCounts.get(entityId) === 1 && pins.get(address(node, port))) nodes.set(entityId, node);
  }
  return nodes;
}

type Publication = NonNullable<EvaluationRuntime["currentEvaluation"]>;
type Exact = ReturnType<typeof createExactAppSessionV2>;
type Owner = NonNullable<ReturnType<Exact["active"]>>;
type Frame = InteractiveViewportPointFrame;
type Point = [number, number, number];
type Layer = Readonly<{name: string; version: number; shell?: LayerState}>;
type ViewportPick = Readonly<{entityId: string; node: string; publication: Publication; workspace: object}>;

export type BlueprintPreviewMovePortsV2 = {
  graph: PickRuntime;
  result(): EvaluationResult | null;
  workspace: {readonly session: object; readonly revision: number; getKernelReadProjectionV2(): KernelReadProjectionV2 | undefined};
  exact: PickExact;
  blankEligible(): boolean;
  grouped(): boolean;
  activeLayer(): Layer;
  eligibleViewport(): boolean;
  ownsPreviewSelection(node: string): boolean;
  session(): InteractiveSessionState | null;
  setSession(session: InteractiveSessionState | null): void;
  generation(): number;
  frame(): Frame;
  frameCurrent(frame: Frame): boolean;
  units(): MeasurementUnit;
  cursor(): Point;
  catalog(): ReadonlyMap<string, NodeSpec>;
  history(): BlueprintMoveHistoryV2 | null;
  compile(): void;
  selectNode(node: string, ownsMove: boolean): void;
  nativeSelected(bodyId: string, lease: ExactAuthoringLeaseV2): void;
  id(kind: "node" | "wire" | "body"): string;
  log(kind: "info" | "error" | "result", message: string): void;
};
type PickRuntime = Pick<EvaluationRuntime, "current" | "currentEvaluation">;
type PickExact = Pick<Exact, "active" | "current" | "blankEpoch" | "ensure">;
const sameLease = (a: ExactAuthoringLeaseV2 | undefined, b: ExactAuthoringLeaseV2 | undefined) =>
  a?.documentId === b?.documentId && a?.revision === b?.revision;

export function createBlueprintPreviewMoveControllerV2(
  live: () => BlueprintPreviewMovePortsV2,
  publish: (preview: InteractivePreview | null) => void,
  changed: () => void,
  backendFactory: () => EvaluationBackend = createEvaluationBackend,
) {
  let picked: ViewportPick | undefined;
  let nextPick: {workspace:object;graph:BlueprintGraph;node:string;port:string}|undefined;
  let cached: {pick:ViewportPick; graph:BlueprintGraph; receipt:ReturnType<typeof readExactBodyMoveReceipt>}|undefined;
  const modes = new Map<string, BlueprintMoveModeV2>();
  let modeWorkspace: object | undefined, modeGraph: BlueprintGraph | undefined;
  let backend: EvaluationBackend | undefined;
  let evaluation = Promise.resolve<unknown>(undefined);
  let linkedHistory: {workspace: object} | undefined;
  type MoveCommand={scope:()=>boolean;abort:AbortController;session:InteractiveSessionState|null};
  let command:MoveCommand|undefined;
  const draw = createBlueprintPreviewDrawSlot(publish);
  const gesture = createBlueprintPreviewMoveGesture({
    session: () => live().session(),
    setSession(next) {
      const active = command;
      if (active) active.session = next;
      live().setSession(next);
      if (!next && active && command === active) {
        command = undefined;
        active.abort.abort();
      }
    },
    generation: () => live().generation(),
    frameCurrent: frame => live().frameCurrent(frame),
    cursor: () => live().cursor(),
    report: message => live().log("info", message),
  });

  function selection() {
    const h = live(), pub = h.graph.currentEvaluation;
    if (!picked || !pub || pub !== picked.publication || h.workspace.session !== picked.workspace ||
        !h.eligibleViewport() || !h.ownsPreviewSelection(picked.node)) return;
    const graph=h.graph.current, visible=h.result();
    if(visible!==pub.result)return;
    if(cached?.pick!==picked||cached.graph!==graph)
      cached={pick:picked,graph,receipt:readExactBodyMoveReceipt(graph,visible,pub,picked.entityId)};
    const receipt=cached.receipt;
    if (receipt?.cardinality === "single") return {receipt, pub};
  }
  function refreshModes() {
    const here=live(), workspace=here.workspace.session, graph=here.graph.current;
    if(modeWorkspace!==workspace||modeGraph!==graph){modes.clear();modeWorkspace=workspace;modeGraph=graph;}
  }
  function modeKey(receipt: NonNullable<ReturnType<typeof selection>>["receipt"]) {
    refreshModes();
    const {node,port} = receipt.source, kind = receipt.graph.nodes.find(n=>n.id===node)?.kind;
    return JSON.stringify([node, exactBlueprintStaticAliasPair(kind,port)?.[0] ?? port]);
  }
  function readMode() {
    const picked = selection();
    return picked ? modes.get(modeKey(picked.receipt)) ?? "linked" : "linked";
  }
  function pick(id: string) {
    nextPick=undefined;
    const h = live(), pub = h.graph.currentEvaluation;
    if (!pub || !h.eligibleViewport()) return;
    const node = blueprintMovePreviewNodesV2(h.result(), pub.result).get(id);
    if (!node) return;
    const graph=h.graph.current, receipt=readExactBodyMoveReceipt(graph,h.result(),pub,id);
    picked = {entityId: id, node, publication: pub, workspace: h.workspace.session};
    cached = {pick:picked,graph,receipt};
    h.selectNode(node,receipt?.cardinality==="single");
    changed();
  }
  function cancel() {
    gesture.cancel();
    command?.abort.abort();
    command = undefined;
    draw.clear();
  }
  function dispose() {
    cancel();
    picked = undefined;cached=undefined;nextPick=undefined;
    linkedHistory = undefined;
    modes.clear();modeWorkspace=undefined;modeGraph=undefined;
    backend?.dispose();
    backend = undefined;
    evaluation = Promise.resolve(undefined);
  }

  function canRoute(parsed:ParsedCommand,ownsAiSession?:()=>boolean){return parsed.spec.name==="Move"&&!parsed.rawArgs.trim()&&!parsed.inMacro&&!ownsAiSession&&!!selection();}
  function route(parsed: ParsedCommand, ownsAiSession?: () => boolean): boolean {
    if(!canRoute(parsed,ownsAiSession))return false;
    const hit = selection();
    if (!hit) return false;
    const h = live();
    // The normal dispatcher must not accidentally move an earlier model pick.
    if (command || h.session()) return true;

    const {receipt, pub} = hit, mode = modes.get(modeKey(receipt)) ?? "linked", workspace = h.workspace.session, revision = h.workspace.revision;
    const graph = h.graph.current, frame = h.frame(), generation = h.generation(), layer = h.activeLayer();
    const native = h.exact.active(), nativeLease = h.exact.current(), blank = h.exact.blankEpoch();
    const base = {graph, publication: pub, documentId: nativeLease?.documentId, revision, layerVersion: layer.version};
    let claimed: Owner | undefined, dispatched = false;
    const active:MoveCommand = {scope:()=>dispatched
      ? command===active&&live().workspace.session===workspace&&active.session===live().session()&&live().eligibleViewport()
      : scope()&&nativeCurrent(), abort: new AbortController(), session: null as InteractiveSessionState | null};
    command = active;
    function scope() {
      const here = live(), selected = here.activeLayer();
      return command === active && !here.grouped() && !active.abort.signal.aborted && active.session === here.session() &&
        here.eligibleViewport() && here.ownsPreviewSelection(receipt.source.node) && here.workspace.session === workspace &&
        here.workspace.revision === revision && here.graph.current === graph && here.graph.currentEvaluation === pub &&
        here.result() === pub.result && selected.name === layer.name && selected.version === layer.version &&
        here.generation() === generation && here.frameCurrent(frame);
    }
    function nativeCurrent() {
      const exact = live().exact, owner = exact.active(), lease = exact.current();
      if (native) return owner === native && sameLease(lease, nativeLease);
      return claimed ? owner === claimed && (!lease || lease.revision === 0) :
        !owner && !lease && exact.blankEpoch() === blank;
    }
    const draft = new BlueprintPreviewMoveSession({
      read: () => scope() && nativeCurrent() ? base : undefined,
      catalog: () => live().catalog(),
      evaluate(next,output) {
        const engine = backend ??= backendFactory();
        // Serialize across gestures as well as within a gesture: an Esc
        // cannot remove an already-running message from the worker.
        const pending = evaluation.then(() => {
          if (!scope() || backend !== engine) throw Error("Blueprint move expired");
          return engine.evaluate(next,output);
        });
        evaluation = pending.catch(() => undefined);
        return pending;
      },
      show: draw.show,
      linked(before, next,output) {
        if (!scope() || !nativeCurrent() || !live().history()?.commit(before.graph, next)) return false;
        linkedHistory = {workspace};
        const here=live();nextPick={workspace,graph:here.graph.current,...output};
        here.selectNode(output.node,true);here.compile();
        return true;
      },
      async independent(_before, candidate) {
        if (!scope() || !nativeCurrent()) return false;
        const exact = live().exact, ready = candidate.result.exactBlueprint;
        if (!ready?.complete) return false;
        const owner = native ?? (blank && await exact.ensure(
          () => scope() && nativeCurrent() && (!claimed ? live().blankEligible() : true),
          {epoch: blank, claim(o) {
            if (!scope() || !nativeCurrent() || !live().blankEligible()) return false;
            claimed = o;
            return true;
          }},
        ));
        const lease = exact.current();
        if (!owner || !lease || !scope() || !nativeCurrent() || owner !== exact.active() || !owner.controller.canSave()) {
          if (scope()) live().log("info", "Move: use a writable exact document or an empty scene.");
          return false;
        }
        const currentLayer = live().activeLayer();
        const layerTarget = resolveExactBlueprintLayerV2(live().workspace.getKernelReadProjectionV2(), currentLayer.name, currentLayer.shell);
        if (layerTarget.kind === "rejected") {live().log("info", "Move: "+layerTarget.reason);return false;}
        const publication = {graph:candidate.graph,evaluationRevision:pub.revision,complete:ready.complete,pins:ready.pins};
        const plan = prepareExactBlueprintBakeV2(publication, publication, {kind:"pin", ...candidate.output}, lease,
          () => live().id("body"), layerTarget.layer);
        if (plan.kind !== "ready" || plan.request.outputs.length !== 1) return false;
        dispatched = true;
        const priorLinkedHistory = linkedHistory;
        // A sent native write must finish its authoritative receipt even if
        // the user leaves the gesture; cancel only the uncommitted draft.
        const baked = await owner.controller.bakeBlueprint(plan.lease, plan.request);
        if (baked.kind !== "published") {
          if (command === active) live().log("error", "Move: native Bake returned "+baked.kind+".");
          return false;
        }
        // Do not alter the focus of a new document or gesture while awaiting
        // the authoritative write. Native revision has legitimately advanced.
        const here = live(), publishedLease = here.exact.current();
        const currentDocument = here.workspace.session === workspace && here.exact.active() === owner &&
          publishedLease && publishedLease.documentId === lease.documentId && publishedLease.revision === baked.revision;
        // The model owns the completed native edit even if Esc kept the
        // preview selected while a sent write finished. Preserve a newer lane.
        if (currentDocument && linkedHistory === priorLinkedHistory) linkedHistory = undefined;
        if (currentDocument && command === active && active.session === here.session() &&
            here.eligibleViewport() && here.ownsPreviewSelection(receipt.source.node)) {
          picked = undefined;cached=undefined;
          here.nativeSelected(plan.request.outputs[0]!.body, publishedLease);
          changed();
        }
        return true;
      },
    }, base, receipt, mode, {node:h.id("node"),wire:h.id("wire")});
    if (!gesture.start(draft, frame, h.units())) {
      command = undefined;
      active.abort.abort();
    }
    return true;
  }


  return {
    pick, route, canRoute, cancel, dispose, ownsViewportGesture:()=>!!command&&command.scope(),
    clearPick(){nextPick=undefined;if(picked){picked=undefined;cached=undefined;changed();}},
    hover(point: Point) {gesture.hover(point);},
    refresh() {
      refreshModes();if(command&&!command.scope())cancel();
      const pending=nextPick,here=live();if(!pending)return;
      if(pending.workspace!==here.workspace.session||pending.graph!==here.graph.current||!here.ownsPreviewSelection(pending.node)||!here.eligibleViewport()){nextPick=undefined;return;}
      const pub=here.graph.currentEvaluation,visible=here.result();if(!pub||visible!==pub.result)return;
      const rows=visible.exactBlueprint?.visuals?.filter(v=>v.node===pending.node&&v.port===pending.port)??[];
      nextPick=undefined;
      if(rows.length===1&&readExactBodyMoveReceipt(here.graph.current,visible,pub,rows[0]!.entityId)?.cardinality==="single"){
        picked={entityId:rows[0]!.entityId,node:pending.node,publication:pub,workspace:pending.workspace};cached=undefined;changed();
      }
    },
    mode: readMode,
    setMode(next: BlueprintMoveModeV2) {
      const hit=selection();
      if (hit && readMode()!==next) {modes.set(modeKey(hit.receipt),next);changed();}
    },
    selected: () => selection()?.receipt,
    travel(direction: "undo" | "redo", ownsGraphFocus: boolean) {
      const p = live();
      const history=p.history();
      if (!ownsGraphFocus || linkedHistory?.workspace !== p.workspace.session || !history) return undefined;
      // undefined means the model may own the command; false means
      // the linked graph lane owns it but has no applicable history entry.
      return history.travel(direction);
    },
  };
}

export function useBlueprintPreviewMoveV2(ports: Omit<BlueprintPreviewMovePortsV2,"catalog"> & {catalog:readonly NodeSpec[]}) {
  const catalog = useMemo(() => new Map(ports.catalog.map(spec => [spec.kind,spec])), [ports.catalog]);
  const live = {...ports, catalog: () => catalog};
  const current = useRef<BlueprintPreviewMovePortsV2>(live);
  current.current = live;
  const enabled = ports.eligibleViewport();
  const [preview, setPreview] = useState<InteractivePreview | null>(null);
  const [, change] = useState(0);
  const control = useMemo(() => createBlueprintPreviewMoveControllerV2(() => current.current, setPreview, () => change(n => n + 1)), []);
  useLayoutEffect(() => {if (!enabled) control.cancel(); else control.refresh();});
  useEffect(() => control.dispose, [control]);
  return {control, preview:enabled ? preview : null, selected:control.selected(), mode:control.mode()};
}
