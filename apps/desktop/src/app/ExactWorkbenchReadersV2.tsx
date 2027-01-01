import {NativeQuantityInspector} from "./NativeQuantityInspectorV2";
import type {ExactExchangeScope} from "./exactExchangeV2";
import {lazy, useMemo, useSyncExternalStore} from "react";
import type {Viewport3DProps} from "../components/Viewport3D";
import type {ArchInspectorProps, ExactV2MultiSelection} from "../components/ArchInspector";
import RhinoStatusBar, {type RhinoStatusBarProps} from "../components/RhinoStatusBar";
import type {createExactInteractionSelectionV2} from "./exactInteractionSelectionV2";
import {resolveExactBatchSelectionV2} from "./exactBatchTargetsV2";
import type {KernelReadProjectionV2} from "./kernelReadProjectionV2";

const Viewport3D = lazy(() => import("../components/Viewport3D"));
const Tree=lazy(()=>import("../bim/Tree").then(m=>({default:m.Tree})));
const ArchInspector = lazy(() => import("../components/ArchInspector"));

type ExactSelectionSourceV2 = Pick<ReturnType<typeof createExactInteractionSelectionV2>, "get" | "subscribe">;
type ExactInteractionSelectionV2 = ReturnType<ExactSelectionSourceV2["get"]>;

// Exact Blueprint bodies are transient display projections. Count only committed scene objects
// here; ExactRhinoStatusBar separately adds the actual native document objects.
export function countStatusObjectsOutsideExactV2(
  exactBlueprint: boolean,
  sceneMeshes: readonly {id:string}[],
  renderedMeshCount: number,
  deletedMeshIds: readonly string[],
  curveCount: number,
): number {
  if (!exactBlueprint) return renderedMeshCount + curveCount;
  const deleted = new Set(deletedMeshIds);
  return sceneMeshes.filter(mesh => !deleted.has(mesh.id)).length + curveCount;
}

export function countExactObjectsV2(readView: KernelReadProjectionV2 | undefined): number {
  if (!readView) return 0;
  const instances = readView.documentGraph?.status === "ready"
    ? readView.documentGraph.instances.filter((i) => i.owner.kind === "model").length
    : 0;
  return readView.caches.length + (readView.curveCaches?.length ?? 0) + (readView.pointCaches?.length ?? 0) + instances;
}

export function collectExactSelectionV2(
  snapshot: ExactInteractionSelectionV2,
  readView: KernelReadProjectionV2 | undefined,
): ExactV2MultiSelection {
  if (!readView || snapshot.view !== readView) {
    return {bodyIds: [], curveIds: [], pointIds: []};
  }
  const bodies = new Set<string>();
  const curves = new Set<string>();
  const points = new Set<string>();
  if (snapshot.body?.pick.bodyId) bodies.add(snapshot.body.pick.bodyId);
  if (snapshot.curve?.entityId) curves.add(snapshot.curve.entityId);
  if (snapshot.group) {
    for (const pick of snapshot.group.bodies) bodies.add(pick.bodyId);
    for (const pick of snapshot.group.curves) curves.add(pick.entityId);
    for (const pick of snapshot.group.points ?? []) points.add(pick.entityId);
  }
  return {bodyIds: [...bodies], curveIds: [...curves], pointIds: [...points]};
}

export function countExactSelectionV2(
  snapshot: ExactInteractionSelectionV2,
  readView: KernelReadProjectionV2 | undefined,
): number {
  const {bodyIds, curveIds, pointIds} = collectExactSelectionV2(snapshot, readView);
  const instances = readView && snapshot.view === readView ? (snapshot.drawingOccurrences?.length ?? 0) : 0;
  return bodyIds.length + curveIds.length + pointIds.length + instances;
}

// Keep a committed selection's render work at the two consumers instead of
// synchronously rebuilding the entire workbench on each exact pointer-up.
export function ExactViewport3D({selectionSource,kernelViewportV2,...props}: Omit<Viewport3DProps,
  "exactSelectionV2" | "exactGumballSelectionV2" | "exactMarqueeSelectionV2"> & {selectionSource:ExactSelectionSourceV2}) {
  const snapshot=useSyncExternalStore(selectionSource.subscribe,selectionSource.get);
  const current=snapshot.view===kernelViewportV2?.view?snapshot:undefined;
  const selectedCurve=current?.curve;
  // Ghost presentation and host rerenders must not create a new component selection.
  const selectedComponents=useMemo(()=>current?.subObjects??(current?.body?.intent==="subObject"&&current.body.previous?[current.body.previous]:undefined),[current]);
  const gumball=useMemo(()=>{
    // Command operands still highlight, but idle transform handles must not capture the next pick.
    if(kernelViewportV2?.orderedPicking)return;
    const selection=resolveExactBatchSelectionV2(snapshot,kernelViewportV2);
    return selection?{snapshot,selection}:undefined;
  // A native ghost changes only the presentation wrapper; its own paint must
  // not retire the captured Gumball gesture. The native proof functions, read
  // projection and selection snapshot still define the live owner.
  },[snapshot,kernelViewportV2?.view,kernelViewportV2?.orderedPicking,kernelViewportV2?.bodyEditSelection,kernelViewportV2?.ownsCurve,kernelViewportV2?.ownsPoint]);
  const displayBinding=useMemo(()=>kernelViewportV2?.curve && selectedCurve
    ? {...kernelViewportV2,curve:{...kernelViewportV2.curve,selected:selectedCurve}} : kernelViewportV2,
    [kernelViewportV2,selectedCurve]);
  return <Viewport3D {...props} kernelViewportV2={displayBinding} exactSelectionV2={current?.body?.pick}
    exactSelectionIntentV2={current?.subObjects?.length?"subObject":current?.body?.intent} exactSubObjectsV2={selectedComponents}
    exactSubPickV2={current?.body?.intent==="subObject"?current.body.pick:undefined} exactGumballSelectionV2={gumball} exactMarqueeSelectionV2={current?.group}/>;
}

export function ExactArchInspector({selectionSource,readView,quantityScope,...props}: Omit<ArchInspectorProps,"exactV2Selection"|"exactV2MultiSelection"> &
    {selectionSource:ExactSelectionSourceV2;readView:KernelReadProjectionV2|undefined;quantityScope?:ExactExchangeScope}) {
  const snapshot=useSyncExternalStore(selectionSource.subscribe,selectionSource.get,selectionSource.get);
  const single = snapshot.view===readView ? snapshot.body??null : null;
  const multi = useMemo(() => {
    if (single || !readView || snapshot.view !== readView) return null;
    const collected = collectExactSelectionV2(snapshot, readView);
    const total = collected.bodyIds.length + collected.curveIds.length + collected.pointIds.length;
    return total > 0 ? collected : null;
  }, [single, snapshot, readView]);
  return <ArchInspector {...props} bimTree={enabled=>props.bim&&readView&&(enabled||props.bim.ifc||props.bim.hidden.size>0)?<Tree view={readView} bim={props.bim} zh={props.language==="zh-CN"} selected={single?.pick.bodyId??multi?.bodyIds[0]} selectedIds={multi?.bodyIds}/>:null} exactV2Selection={single} exactV2MultiSelection={multi} nativeQuantityPanel={quantityScope&&readView?<NativeQuantityInspector session={quantityScope} view={readView} snapshot={snapshot} units={props.units}/>:undefined}/>;
}

export function ExactRhinoStatusBar({selectionSource,readView,selectedCount,totalObjects,...props}: RhinoStatusBarProps &
    {selectionSource:ExactSelectionSourceV2;readView:KernelReadProjectionV2|undefined}) {
  const snapshot=useSyncExternalStore(selectionSource.subscribe,selectionSource.get,selectionSource.get);
  const exactSelected = countExactSelectionV2(snapshot, readView);
  const exactTotal = countExactObjectsV2(readView);
  return <RhinoStatusBar {...props} selectedCount={selectedCount + exactSelected} totalObjects={totalObjects + exactTotal} />;
}
