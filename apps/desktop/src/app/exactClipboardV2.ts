import {resolveExactBatchSelectionV2, type ExactBatchTargetV2} from "./exactBatchTargetsV2";
import {exactBatchTransformCommandV2} from "./exactTransformGestureV2";
import type {ExactAuthoringLeaseV2} from "./exactAuthoringV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import type {bindKernelViewportV2} from "./kernelViewportV2";
import type {Pt} from "./types";

export interface ExactClipboardPortsV2 {
  exactPicks(): ReturnType<ReturnType<typeof createExactInteractionSelectionV2>["get"]>;
  viewV2(): ReturnType<typeof bindKernelViewportV2> | undefined;
  readView(): KernelReadProjectionV2 | undefined;
  lease(): ExactAuthoringLeaseV2 | undefined;
  execute(lease: ExactAuthoringLeaseV2, command: Readonly<Record<string, unknown>>): Promise<{kind: string; code?: string; message?: string}>;
  log(kind: "info" | "result" | "error", text: string): void;
}

export interface ExactClipboardV2 {
  hasContent(): boolean;
  copy(): boolean;
  paste(delta?: Pt): boolean;
  duplicate(delta?: Pt): boolean;
}

type SavedEntry = {
  documentId: string;
  targets: readonly ExactBatchTargetV2[];
};

function allTargetsExistInView(targets:readonly ExactBatchTargetV2[],view:KernelReadProjectionV2):boolean {
  const entities=new Set([...view.caches.map(b=>b.bodyId),...(view.curveCaches??[]).map(c=>c.entityId),
    ...(view.pointCaches??[]).map(p=>p.entityId)]);
  const instances=new Set(view.documentGraph?.status==="ready"?
    view.documentGraph.instances.filter(i=>i.owner.kind==="model"&&i.mode==="normal").map(i=>i.id):[]);
  return targets.length>0&&targets.every(t=>(t.kind==="instance"?instances:entities).has(t.id));
}

export function createExactClipboardV2(ports: () => ExactClipboardPortsV2): ExactClipboardV2 {
  let saved: SavedEntry | undefined;

  async function runCopyBatch(
    label: "Paste" | "Duplicate",
    targets: readonly ExactBatchTargetV2[],
    lease: ExactAuthoringLeaseV2,
    view: KernelReadProjectionV2,
    delta: Pt,
  ) {
    const p = ports();
    const entityIds = new Set(targets.filter(t => t.kind === "entity").map(t => t.id));
    const instanceIds = targets.filter(t => t.kind === "instance").map(t => t.id);
    const cmd = exactBatchTransformCommandV2(
      {targets, bodies: view.caches.filter(b => entityIds.has(b.bodyId)),
        curves: (view.curveCaches ?? []).filter(c => entityIds.has(c.entityId)),
        points: (view.pointCaches ?? []).filter(pt => entityIds.has(pt.entityId)),
        ...(instanceIds.length ? {instances: instanceIds} : {})},
      view,
      {kind: "move", world_displacement: {x: delta[0], y: delta[1], z: delta[2]}},
      true,
    );
    if (!cmd) {
      p.log("error", `${label}: native destination budget exceeded.`);
      return;
    }
    try {
      const result = await p.execute(lease, cmd);
      if (result.kind === "published") {
        p.log("result", `${label}: duplicated ${targets.length} exact object(s).`);
      } else {
        p.log("error", `${label}: ${result.message ?? result.code ?? result.kind}.`);
      }
    } catch {
      p.log("error", `${label}: exact copy not confirmed.`);
    }
  }

  return {
    hasContent() {
      const lease = ports().lease();
      return !!saved && !!lease && saved.documentId === lease.documentId && saved.targets.length > 0;
    },
    copy() {
      const p = ports();
      const selection = resolveExactBatchSelectionV2(p.exactPicks(), p.viewV2());
      const lease = p.lease();
      if (!selection || !selection.targets.length || !lease) return false;
      saved = {documentId: lease.documentId, targets: [...selection.targets]};
      p.log("result", `Copy: ${selection.targets.length} exact object(s) copied — Ctrl+V pastes an offset copy.`);
      return true;
    },
    paste(delta: Pt = [10, 0, 0]) {
      const p = ports();
      const lease = p.lease();
      const view = p.readView();
      if (!saved) { p.log("info", "Paste: exact clipboard is empty."); return false; }
      if (!lease || !view || saved.documentId !== lease.documentId) { p.log("info", "Paste: clipboard belongs to another document."); return false; }
      if (!allTargetsExistInView(saved.targets,view)) { p.log("info", "Paste: the complete copied selection is no longer available. Nothing was pasted."); return false; }
      void runCopyBatch("Paste", saved.targets, lease, view, delta);
      return true;
    },
    duplicate(delta: Pt = [10, 0, 0]) {
      const p = ports();
      const selection = resolveExactBatchSelectionV2(p.exactPicks(), p.viewV2());
      const lease = p.lease();
      const view = p.readView();
      if (!selection || !selection.targets.length || !lease || !view) { p.log("info", "Duplicate: select editable exact objects first."); return false; }
      void runCopyBatch("Duplicate", selection.targets, lease, view, delta);
      return true;
    },
  };
}
